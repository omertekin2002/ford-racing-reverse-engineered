; Analyst label: normalize3_to; export span 0x0042b6d0..0x0042b73c
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042b6d0 51                       push ecx
0042b6d1 55                       push ebp
0042b6d2 89e5                     mov ebp, esp
0042b6d4 83ec14                   sub esp, 0x14
0042b6d7 89c1                     mov ecx, eax
0042b6d9 d902                     fld dword ptr [edx]
0042b6db d8c8                     fmul st(0)
0042b6dd d94204                   fld dword ptr [edx + 4]
0042b6e0 d8c8                     fmul st(0)
0042b6e2 d94208                   fld dword ptr [edx + 8]
0042b6e5 d9ca                     fxch st(2)
0042b6e7 dec1                     faddp st(1)
0042b6e9 d9c9                     fxch st(1)
0042b6eb d84a08                   fmul dword ptr [edx + 8]
0042b6ee dec1                     faddp st(1)
0042b6f0 d9fa                     fsqrt 
0042b6f2 d9ee                     fldz 
0042b6f4 d9c9                     fxch st(1)
0042b6f6 d95df4                   fstp dword ptr [ebp - 0xc]
0042b6f9 d85df4                   fcomp dword ptr [ebp - 0xc]
0042b6fc dfe0                     fnstsw ax
0042b6fe 9e                       sahf 
0042b6ff 7322                     jae 0x42b723
0042b701 d9e8                     fld1 
0042b703 d902                     fld dword ptr [edx]
0042b705 d9c9                     fxch st(1)
0042b707 d875f4                   fdiv dword ptr [ebp - 0xc]
0042b70a d9c9                     fxch st(1)
0042b70c d8c9                     fmul st(1)
0042b70e d919                     fstp dword ptr [ecx]
0042b710 d94204                   fld dword ptr [edx + 4]
0042b713 d8c9                     fmul st(1)
0042b715 d95904                   fstp dword ptr [ecx + 4]
0042b718 d84a08                   fmul dword ptr [edx + 8]
0042b71b d95908                   fstp dword ptr [ecx + 8]
0042b71e 89ec                     mov esp, ebp
0042b720 5d                       pop ebp
0042b721 59                       pop ecx
0042b722 c3                       ret 
0042b723 c7410400000000           mov dword ptr [ecx + 4], 0
0042b72a c7410800000000           mov dword ptr [ecx + 8], 0
0042b731 c70100000000             mov dword ptr [ecx], 0
0042b737 89ec                     mov esp, ebp
0042b739 5d                       pop ebp
0042b73a 59                       pop ecx
0042b73b c3                       ret 
