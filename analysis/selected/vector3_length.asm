; Analyst label: vector3_length; export span 0x0042b830..0x0042b853
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042b830 55                       push ebp
0042b831 89e5                     mov ebp, esp
0042b833 83ec0c                   sub esp, 0xc
0042b836 d900                     fld dword ptr [eax]
0042b838 d8c8                     fmul st(0)
0042b83a d94004                   fld dword ptr [eax + 4]
0042b83d d8c8                     fmul st(0)
0042b83f d94008                   fld dword ptr [eax + 8]
0042b842 d9ca                     fxch st(2)
0042b844 dec1                     faddp st(1)
0042b846 d9c9                     fxch st(1)
0042b848 d84808                   fmul dword ptr [eax + 8]
0042b84b dec1                     faddp st(1)
0042b84d d9fa                     fsqrt 
0042b84f 89ec                     mov esp, ebp
0042b851 5d                       pop ebp
0042b852 c3                       ret 
