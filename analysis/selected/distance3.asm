; Analyst label: distance3; export span 0x0042ba30..0x0042ba58
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042ba30 55                       push ebp
0042ba31 89e5                     mov ebp, esp
0042ba33 83ec0c                   sub esp, 0xc
0042ba36 d900                     fld dword ptr [eax]
0042ba38 d822                     fsub dword ptr [edx]
0042ba3a dcc8                     fmul st(0), st(0)
0042ba3c d94004                   fld dword ptr [eax + 4]
0042ba3f d86204                   fsub dword ptr [edx + 4]
0042ba42 dcc8                     fmul st(0), st(0)
0042ba44 d94008                   fld dword ptr [eax + 8]
0042ba47 d9c9                     fxch st(1)
0042ba49 dec2                     faddp st(2)
0042ba4b d86208                   fsub dword ptr [edx + 8]
0042ba4e dcc8                     fmul st(0), st(0)
0042ba50 dec1                     faddp st(1)
0042ba52 d9fa                     fsqrt 
0042ba54 89ec                     mov esp, ebp
0042ba56 5d                       pop ebp
0042ba57 c3                       ret 
