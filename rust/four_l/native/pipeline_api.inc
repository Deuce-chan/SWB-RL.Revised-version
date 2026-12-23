API void prepare41(Runner*r) try{r->prepare();} GUARD
API void submit41(Runner*r,int slot,int n,float*x,uint8_t*m,int64_t*k,float*u,float*d,int sample) try{
    r->submit(slot,n,x,m,k,u,d,sample!=0);
} GUARD
API void receive41(Runner*r,int slot,int64_t*a) try{r->receive(slot,a);} GUARD
API int64_t replays41(Runner*r){return r->replays;}
