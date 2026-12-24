// All capture buffers are owned for the lifetime of the runner.
// Fixed shape prevents co-batched games from changing GEMM dimensions.
static constexpr int tile=64;
struct Slot {
    T advice, rows, keys, masks, u, actions, val, keep;
    c10::Event done{c10::DeviceType::CUDA};
    int n=0;
    void init(int width){
        auto pin=torch::device(kCPU).pinned_memory(true);
        advice=torch::empty({tile,1034},pin);
        rows=torch::empty({tile,width},pin);
        keys=torch::empty({tile},pin.dtype(kInt64));
        keep=torch::empty({tile},pin.dtype(kInt64));
        masks=torch::empty({tile,112},pin.dtype(kUInt8));
        u=torch::empty({tile},pin);
        actions=torch::empty({tile},pin.dtype(kInt64));
        val=torch::empty({tile},pin);
    }
};
Slot slots[2];
c10::Stream stream=c10::impl::VirtualGuardImpl(c10::DeviceType::CUDA).getStreamFromGlobalPool(c10::Device(kCUDA,0));
std::unique_ptr<at::cuda::CUDAGraph> graph;
T gx,gh;
std::array<T,3> gr;
int64_t replays=0;
void prepare(){
    if(graph)return;
    NoGradGuard ng;
    c10::StreamGuard guard(stream);
    for(auto& s:slots)s.init(width);
    gx=torch::zeros({tile,width},torch::device(kCUDA));
    gh=torch::zeros({tile,512},torch::device(kCUDA));
    for(int i=0;i<3;i++)gr=forward41(table,gx,gh);
    stream.synchronize();
    graph=std::make_unique<at::cuda::CUDAGraph>();
    graph->capture_begin();
    gr=forward41(table,gx,gh);
    graph->capture_end();
    graph->replay();
    stream.synchronize();
    std::cout<<"graph_ready tile=64 pinned="<<slots[0].rows.is_pinned()<<" buffers=2"<<std::endl;
}
T adjust(const T& scores,const T& advice){
    auto x=advice.narrow(1,26,1008).view({-1,112,9});
    auto mix=(5*advice.narrow(1,0,26).matmul(params[0].t())).softmax(1)-0.25;
    return scores+x.select(2,0)+(mix.unsqueeze(1)*x.narrow(2,1,4)).sum(2)
           +(params[1]*x.narrow(2,5,4)).sum(2);
}
void submit(int slot,int n,const float* rows,const uint8_t* masks,const int64_t* seats,const float* uniforms,const float* hints,bool sample){
    NoGradGuard ng;
    c10::StreamGuard guard(stream);
    auto& s=slots[slot];
    TORCH_CHECK(graph && n>0 && n<=tile && !s.n);
    const auto state_rows = state.size(0);
    for (int i = 0; i < n; ++i) {
        TORCH_CHECK(seats[i] >= 0 && seats[i] < state_rows, "Four L recurrent state index out of range");
    }
    s.n=n;
    memcpy(s.rows.data_ptr(),rows,n*width*sizeof(float));
    memcpy(s.keys.data_ptr(),seats,n*sizeof(int64_t));
    memcpy(s.masks.data_ptr(),masks,n*112);
    memcpy(s.u.data_ptr(),uniforms,n*sizeof(float));
    memcpy(s.advice.data_ptr(),hints,n*1034*sizeof(float));
    auto advice=s.advice.narrow(0,0,n).to(kCUDA,true);
    auto x=gx.narrow(0,0,n);
    x.copy_(s.rows.narrow(0,0,n),true);
    auto keys=s.keys.narrow(0,0,n).to(kCUDA,true);
    auto mask=s.masks.narrow(0,0,n).to(kCUDA,kBool,true);
    auto h=gh.narrow(0,0,n);
    h.copy_(state.index_select(0,keys));
    graph->replay(); ++replays;
    auto scores=adjust(gr[0].narrow(0,0,n),advice).masked_fill(mask.logical_not(),-1e9);
    state.index_copy_(0,keys,gr[2].narrow(0,0,n));
    T a;
    if(sample||train){
        auto cdf=scores.softmax(1).cumsum(1);
        auto uniforms_gpu=s.u.narrow(0,0,n).to(kCUDA,true);
#ifdef SWB_FUSED_SAMPLE
        TORCH_CHECK(cdf.is_contiguous() && mask.is_contiguous() && cdf.size(1)==112);
        a=torch::empty({n},keys.options());
        TORCH_CHECK(swb_sample112(cdf.data_ptr<float>(), uniforms_gpu.data_ptr<float>(),
            mask.data_ptr<bool>(), a.data_ptr<int64_t>(), n,
            c10::cuda::getCurrentCUDAStream().stream()) == 0, "SWB sampling kernel failed");
#else
        auto target=uniforms_gpu*cdf.select(1,111);
        a=((cdf>target.unsqueeze(1)) & mask).to(kLong).argmax(1);
#endif
    }else a=scores.argmax(1);
    s.actions.narrow(0,0,n).copy_(a,true);
    if(train){
        auto v=gr[1].narrow(0,0,n).reshape({n});
        s.val.narrow(0,0,n).copy_(v,true);
        auto lp=scores.log_softmax(1).gather(1,a.unsqueeze(1)).flatten();
        // Slot storage stays pinned and is not reused until receive() waits on done.
        auto keep = s.keep.data_ptr<int64_t>();
        int count = 0;
        for(int j=0;j<n;j++)if(seats[j]%2==0)keep[count++]=j;
        if(count){
            auto i=s.keep.narrow(0,0,count).to(kCUDA,true);
            history.push_back({x.index_select(0,i),mask.index_select(0,i),h.index_select(0,i),
                a.index_select(0,i),lp.index_select(0,i),v.index_select(0,i),advice.index_select(0,i)});
        }
    }
    s.done.record(stream);
}
void receive(int slot,int64_t* actions){
    auto& s=slots[slot];
    TORCH_CHECK(s.n>0);
    s.done.synchronize();
    memcpy(actions,s.actions.data_ptr(),s.n*sizeof(int64_t));
    if(train)for(int j=0;j<s.n;++j){
        auto seat=s.keys.data_ptr<int64_t>()[j];
        if(seat%2==0){lanes.push_back(int(seat/2));values.push_back(s.val.data_ptr<float>()[j]);}
    }
    s.n=0;
}
