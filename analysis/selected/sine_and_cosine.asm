; Analyst label: sine_and_cosine; export span 0x0042cf90..0x0042cfb3
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042cf90 55                       push ebp
0042cf91 89e5                     mov ebp, esp
0042cf93 83ec08                   sub esp, 8
0042cf96 d94508                   fld dword ptr [ebp + 8]
0042cf99 d9c0                     fld st(0)
0042cf9b d9fe                     fsin 
0042cf9d d9c9                     fxch st(1)
0042cf9f d9ff                     fcos 
0042cfa1 8b450c                   mov eax, dword ptr [ebp + 0xc]
0042cfa4 d9c9                     fxch st(1)
0042cfa6 d918                     fstp dword ptr [eax]
0042cfa8 8b4510                   mov eax, dword ptr [ebp + 0x10]
0042cfab d918                     fstp dword ptr [eax]
0042cfad 89ec                     mov esp, ebp
0042cfaf 5d                       pop ebp
0042cfb0 c20c00                   ret 0xc
