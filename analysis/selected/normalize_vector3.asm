; Analyst label: normalize_vector3; export span 0x0042b690..0x0042b6cf
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042b690 51                       push ecx
0042b691 55                       push ebp
0042b692 89e5                     mov ebp, esp
0042b694 83ec10                   sub esp, 0x10
0042b697 89c1                     mov ecx, eax
0042b699 d902                     fld dword ptr [edx]
0042b69b d8c8                     fmul st(0)
0042b69d d94204                   fld dword ptr [edx + 4]
0042b6a0 d8c8                     fmul st(0)
0042b6a2 d94208                   fld dword ptr [edx + 8]
0042b6a5 d9ca                     fxch st(2)
0042b6a7 dec1                     faddp st(1)
0042b6a9 d9c9                     fxch st(1)
0042b6ab d84a08                   fmul dword ptr [edx + 8]
0042b6ae dec1                     faddp st(1)
0042b6b0 d9fa                     fsqrt 
0042b6b2 d902                     fld dword ptr [edx]
0042b6b4 d9e8                     fld1 
0042b6b6 def2                     fdivrp st(2)
0042b6b8 d8c9                     fmul st(1)
0042b6ba d919                     fstp dword ptr [ecx]
0042b6bc d94204                   fld dword ptr [edx + 4]
0042b6bf d8c9                     fmul st(1)
0042b6c1 d95904                   fstp dword ptr [ecx + 4]
0042b6c4 d84a08                   fmul dword ptr [edx + 8]
0042b6c7 d95908                   fstp dword ptr [ecx + 8]
0042b6ca 89ec                     mov esp, ebp
0042b6cc 5d                       pop ebp
0042b6cd 59                       pop ecx
0042b6ce c3                       ret 
