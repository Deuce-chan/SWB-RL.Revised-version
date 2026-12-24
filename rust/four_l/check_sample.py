"""Check an opt-in CUDA sampler built by rebuild.ps1 -FusedSample."""
import ctypes
import os
from pathlib import Path
from statistics import median
import sys
from time import perf_counter

import torch


def main(dll: Path) -> None:
    torch.manual_seed(533)
    torch.cuda.init()
    with os.add_dll_directory(str(Path(torch.__file__).parent / "lib")):
        kernel = ctypes.CDLL(str(dll.resolve())).swb_sample112
    ptr = ctypes.c_void_p
    kernel.argtypes = [ptr, ptr, ptr, ptr, ctypes.c_int, ptr]
    kernel.restype = ctypes.c_int
    stream = torch.cuda.current_stream().cuda_stream
    for n in (1, 9, 18, 64, 4096):
        legal = torch.rand((n, 112), device="cuda") > .6
        legal[:, -1] = True
        cdf = torch.randn((n, 112), device="cuda").masked_fill(~legal, -1e9).softmax(1).cumsum(1)
        uniforms = torch.rand(n, device="cuda")
        if n >= 9:
            uniforms[:3] = torch.tensor([0., 1., .5], device="cuda")
            cdf[2, :64] = .5
            cdf[2, 64:] = 1.
            legal[2].fill_(True)
            legal[3].fill_(False)
            for i, column in enumerate((31, 32, 63, 96, 111), 4):
                legal[i].fill_(False)
                legal[i, column] = True
                cdf[i].fill_(1.)
        def reference():
            target = uniforms * cdf[:, -1]
            return ((cdf > target[:, None]) & legal).long().argmax(1)

        def fused():
            out = torch.empty(n, device="cuda", dtype=torch.long)
            code = kernel(cdf.data_ptr(), uniforms.data_ptr(), legal.data_ptr(), out.data_ptr(), n, stream)
            if code:
                raise RuntimeError(f"CUDA error {code}")
            return out

        torch.testing.assert_close(reference(), fused(), rtol=0, atol=0)
        samples = {reference: [], fused: []}
        for _ in range(8):
            for fn in samples:
                torch.cuda.synchronize()
                begin = perf_counter()
                for _ in range(250):
                    fn()
                torch.cuda.synchronize()
                samples[fn].append((perf_counter() - begin) * 4000)
        print(n, {fn.__name__: round(median(t[1:]), 2) for fn, t in samples.items()}, "us/batch")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
