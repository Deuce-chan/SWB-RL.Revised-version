// One warp per CDF. Keep the softmax and cumulative sum in LibTorch so their
// floating-point reduction order and the existing random stream are unchanged.
#include <cuda_runtime.h>
#include <stdint.h>

__global__ void first_legal(const float* cdf, const float* uniform,
                            const bool* legal, int64_t* action) {
    const int lane = threadIdx.x;
    const int row = blockIdx.x;
    const int base = row * 112;
    const float threshold = __fmul_rn(uniform[row], cdf[base + 111]);
    for (int offset = 0; offset < 112; offset += 32) {
        const int j = offset + lane;
        const unsigned candidates = __ballot_sync(
            0xffffffffu, j < 112 && legal[base + j] && cdf[base + j] > threshold);
        if (candidates) {
            if (lane == 0) action[row] = offset + __ffs(candidates) - 1;
            return;
        }
    }
    // Match argmax over an all-zero row (including a threshold equal to 1).
    if (lane == 0) action[row] = 0;
}

extern "C" __declspec(dllexport) int swb_sample112(const float* cdf, const float* uniform,
        const bool* legal, int64_t* action, int n, cudaStream_t stream) {
    first_legal<<<n, 32, 0, stream>>>(cdf, uniform, legal, action);
    return static_cast<int>(cudaGetLastError());
}
