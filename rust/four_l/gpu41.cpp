#define NOMINMAX
#include <torch/types.h>
#include <ATen/ATen.h>
#include <fstream>
#include <filesystem>
#include <torch/optim/adam.h>
#include <torch/serialize.h>
#include <torch/nn/utils/clip_grad.h>
#include <torch/cuda.h>
#include <windows.h>
#include <bcrypt.h>
#include <iostream>
#include <array>
#include <ATen/cuda/CUDAGraph.h>
#ifdef SWB_FUSED_SAMPLE
#include <c10/cuda/CUDAStream.h>
extern "C" int swb_sample112(const float*, const float*, const bool*, int64_t*, int, cudaStream_t);
#endif
#include <c10/core/Event.h>
#include <c10/core/StreamGuard.h>
#include <c10/core/impl/VirtualGuardImpl.h>
using namespace torch;
using T=at::Tensor;
#include "native/forward41.inc"

struct Runner {
    T cpu_image, gpu_image;
    std::vector<T> table;
    std::unique_ptr<optim::Adam> optimizer;
    bool dirty=false;
    T state;
    std::vector<T> params;
    std::vector<std::array<T,7>> history;
    std::vector<int> lanes;
    std::vector<float> values;
    bool train;
    int width;
    Runner(const char* path,int w,int batch,bool training):width(w) {
        TORCH_CHECK(width==292 || width==17047);
        std::ifstream in(std::filesystem::u8path(path),std::ios::binary|std::ios::ate);
        TORCH_CHECK(in && in.tellg()==byte_count,"Invalid Four L weight file");
        cpu_image=torch::empty({byte_count},torch::dtype(kUInt8).device(kCPU));
        in.seekg(0);
        TORCH_CHECK(in.read(reinterpret_cast<char*>(cpu_image.data_ptr()),byte_count));
        unsigned char hash[32];
        TORCH_CHECK(BCryptHash(BCRYPT_SHA256_ALG_HANDLE,nullptr,0,cpu_image.data_ptr<uint8_t>(),
                    static_cast<ULONG>(byte_count),hash,sizeof(hash))==0
                    && !memcmp(expected_hash,hash,sizeof(hash)),"Four L weight hash mismatch");
        gpu_image=cpu_image.to(kCUDA);
        bind_views(table,cpu_image,gpu_image);
        params.assign(table.begin(),table.begin()+param_count);
        reset(batch,training);
    }
    void reset(int batch,bool training){
        TORCH_CHECK(batch>0 && batch<=1024);
        history.clear(); lanes.clear(); values.clear();
        train=training;
        if(dirty) {gpu_image.copy_(cpu_image);dirty=false;}
        for(auto& p:params){
            p.mutable_grad()=T();
            p.set_requires_grad(train);
        }
        state=torch::zeros({2*batch,512},torch::device(kCUDA));
        torch::manual_seed(731);
        torch::cuda::synchronize();
    }
#include "native/pipeline.inc"
    int update(int n,int32_t* winners,double* delta){
        std::vector<float> adv(values.size()),gae(n),next(n),reward(n);
        for(int i=0;i<n;++i) reward[i]=winners[i]==0?1.f:-1.f;
        for(int i=int(values.size())-1;i>=0;--i){
            int l=lanes[i];
            adv[i]=gae[l]=reward[l]+.99f*next[l]-values[i]+.99f*.95f*gae[l];
            next[l]=values[i]; reward[l]=0;
        }
        int64_t count=values.size();
        TORCH_CHECK(count>1);
        std::array<T,7> b;
        for(int k=0;k<7;++k){
            std::vector<T> data;
            for(auto& frame:history) data.push_back(frame[k]);
            b[k]=torch::cat(data);
        }
        auto raw=torch::from_blob(adv.data(),{count},kFloat32).to(kCUDA);
        auto targets=raw+b[5];
        auto norm=(raw-raw.mean())/raw.std(false).clamp_min(1e-6);
        std::vector<T> before;
        for(auto& p:params) before.push_back(p.detach().clone());
        if(!optimizer)optimizer=std::make_unique<optim::Adam>(params,optim::AdamOptions(.0003));
        auto& opt=*optimizer;
        for(int epoch=0;epoch<2;epoch++){
            for(auto i:torch::randperm(count,torch::device(kCUDA).dtype(kInt64)).split(128)){
                auto r=forward41(table,b[0].index_select(0,i),b[2].index_select(0,i));
                auto scores=adjust(r[0],b[6].index_select(0,i)).masked_fill(b[1].index_select(0,i).logical_not(),-1e9);
                auto logp=scores.log_softmax(1);
                auto ratio=(logp.gather(1,b[3].index_select(0,i).unsqueeze(1)).flatten()-b[4].index_select(0,i)).exp();
                auto a=norm.index_select(0,i);
                auto s=at::minimum(ratio*a,ratio.clamp(.8,1.2)*a);
                auto entropy=-(logp*scores.softmax(1)).sum(1);
                auto loss=(-s+.5*(targets.index_select(0,i)-r[1]).square()-.01*entropy).mean();
                opt.zero_grad(); loss.backward();
                nn::utils::clip_grad_norm_(params,.5,2.,true);
                opt.step();
            }
        }
        NoGradGuard nograd;
        std::vector<T> diffs;
        for(size_t j=0;j<params.size();++j) diffs.push_back((params[j]-before[j]).abs().max());
        *delta=torch::stack(diffs).max().item<double>();
        TORCH_CHECK(std::isfinite(*delta)&&*delta>0.);
        torch::cuda::synchronize();
        dirty=true;
        return int(count);
    }
};
#define API extern "C" __declspec(dllexport)
#define GUARD catch(const std::exception& e){std::cerr<<e.what()<<std::endl;std::exit(2);}
API Runner* create41(const char* path,int w,int batch,int train) try {
    // Configure cuBLAS before the first CUDA call, including direct EXE launches.
    TORCH_CHECK(_putenv_s("CUBLAS_WORKSPACE_CONFIG", ":4096:8")==0);
    TORCH_CHECK(LoadLibraryW(L"torch_cuda.dll")!=nullptr);
    TORCH_CHECK(torch::cuda::is_available());
    at::globalContext().setDeterministicAlgorithms(true, false);
    at::globalContext().setAllowTF32CuBLAS(false);
    at::globalContext().setAllowTF32CuDNN(false);
    return new Runner(path,w,batch,train!=0);
} GUARD
API const unsigned char* identity41(){return expected_hash;}
API void reset41(Runner* r,int batch,int train) try {r->reset(batch,train!=0);} GUARD
API void inspect41(Runner* r,int n,float* x,float* h,float* output) try {
    NoGradGuard guard;
    auto a=forward41(r->table,torch::from_blob(x,{n,r->width},kFloat32).to(kCUDA),
                            torch::from_blob(h,{n,512},kFloat32).to(kCUDA));
    auto flat=torch::cat({a[0],a[1].unsqueeze(1),a[2]},1).cpu().contiguous();
    TORCH_CHECK(flat.numel()==int64_t(n)*625);
    memcpy(output,flat.data_ptr<float>(),n*625*sizeof(float));
} GUARD
API void sync41() try {torch::cuda::synchronize();} GUARD
API int update41(Runner* r,int n,int32_t* wins,double* delta) try {return r->update(n,wins,delta);} GUARD
API int python41() {return GetModuleHandleW(L"torch_python.dll")||GetModuleHandleW(L"python3.dll")||GetModuleHandleW(L"python312.dll")||GetModuleHandleW(L"python313.dll");}
API void drop41(Runner* r){delete r;}

#include "native/pipeline_api.inc"



// Separate symbols make stale EXE/DLL combinations fail at load time.
static T contract_tensor(const uint8_t* bytes) {
    return torch::from_blob(const_cast<uint8_t*>(bytes), {32}, kUInt8).clone();
}

API void save_checked41(Runner*r,const char* path,int64_t next,const uint8_t* contract) try {
    torch::cuda::synchronize();
    serialize::OutputArchive out,adam;
    out.write("image",r->gpu_image.cpu(),true);
    out.write("next",torch::tensor({next},kInt64),true);
    out.write("deterministic_version",torch::tensor({int64_t(1)},kInt64),true);
    out.write("training_contract_v1",contract_tensor(contract),true);
    r->optimizer->save(adam);
    out.write("adam",adam);
    out.save_to(path);
} GUARD
API int64_t restore_checked41(Runner*r,const char* path,const uint8_t* contract,int legacy) try {
    NoGradGuard ng;
    serialize::InputArchive in,adam;
    in.load_from(path);
    T image,next;
    in.read("image",image,true);
    in.read("next",next,true);
    TORCH_CHECK(image.sizes()==r->gpu_image.sizes() && image.scalar_type()==kUInt8);
    TORCH_CHECK(next.numel()==1 && next.scalar_type()==kInt64 && next.item<int64_t>() >= 0,
                "Invalid Four L cursor");
    if(r->train){
        T actual;
        if(in.try_read("training_contract_v1",actual,true)) {
            TORCH_CHECK(!legacy, "Legacy import requires a checkpoint without a training contract");
            TORCH_CHECK(actual.scalar_type()==kUInt8 && actual.equal(contract_tensor(contract)),
                        "Incompatible Four L training contract (engine, data, model, action, observation or search)");
        } else {
            TORCH_CHECK(legacy, "Missing Four L training contract. Use --import-legacy only for a trusted deterministic v1 run in a new directory.");
            std::cerr<<"Importing legacy deterministic checkpoint without verified data or engine identity."<<std::endl;
        }
        T version;
        TORCH_CHECK(in.try_read("deterministic_version",version,true) &&
                    version.numel()==1 && version.item<int64_t>()==1,
                    "Training requires a deterministic Four L v1 checkpoint. Old runs are evaluation-only.");
        in.read("adam",adam);
        r->optimizer=std::make_unique<optim::Adam>(r->params,optim::AdamOptions(.0003));
        r->optimizer->load(adam);
    }
    r->gpu_image.copy_(image);
    r->dirty=true;
    torch::cuda::synchronize();
    return next.item<int64_t>();
} GUARD
