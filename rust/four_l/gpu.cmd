@echo off
call "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1
set "T=%~dp0..\..\.venv-cuda\Lib\site-packages\torch"
set "OUT=..\target\four_l_deterministic"
set "FLAGS="
set "EXTRA="
if /I "%~2"=="fused" (
    nvcc -c -arch=native --cudart shared -Xcompiler=/MD native\sample.cu -o "%OUT%\sample.obj" || exit /b 1
    set "FLAGS=/DSWB_FUSED_SAMPLE"
    set EXTRA="%OUT%\sample.obj" /link /LIBPATH:"%~1\..\lib\x64" cudart.lib
)
if not defined EXTRA set "EXTRA=/link"
cl %FLAGS% /I"%~1" /nologo /MD /EHsc /std:c++20 /bigobj /O2 /utf-8 /I"%T%\include" /I"%T%\include\torch\csrc\api\include" /LD /Fo:%OUT%\gpu41.obj gpu41.cpp %EXTRA% /LIBPATH:"%T%\lib" c10.lib torch.lib torch_cpu.lib torch_cuda.lib c10_cuda.lib bcrypt.lib /IMPLIB:%OUT%\gpu41.lib /OUT:%OUT%\gpu41.dll
