@echo off
call "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat" >nul
if errorlevel 1 exit /b 1
set "T=%~dp0..\..\.venv-cuda\Lib\site-packages\torch"
set "OUT=..\target\four_l_deterministic"
cl /I"%~1" /nologo /MD /EHsc /std:c++20 /bigobj /O2 /utf-8 /I"%T%\include" /I"%T%\include\torch\csrc\api\include" /LD /Fo:%OUT%\gpu41.obj gpu41.cpp /link /LIBPATH:"%T%\lib" c10.lib torch.lib torch_cpu.lib torch_cuda.lib c10_cuda.lib bcrypt.lib /IMPLIB:%OUT%\gpu41.lib /OUT:%OUT%\gpu41.dll
