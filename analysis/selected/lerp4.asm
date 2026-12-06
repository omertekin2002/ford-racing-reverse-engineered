; Analyst label: lerp4; export span 0x0042b990..0x0042b9d0
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042b990 55                       push ebp
0042b991 89e5                     mov ebp, esp
0042b993 d903                     fld dword ptr [ebx]
0042b995 d822                     fsub dword ptr [edx]
0042b997 d94508                   fld dword ptr [ebp + 8]
0042b99a d9c9                     fxch st(1)
0042b99c d8c9                     fmul st(1)
0042b99e d802                     fadd dword ptr [edx]
0042b9a0 d918                     fstp dword ptr [eax]
0042b9a2 d94304                   fld dword ptr [ebx + 4]
0042b9a5 d86204                   fsub dword ptr [edx + 4]
0042b9a8 d8c9                     fmul st(1)
0042b9aa d84204                   fadd dword ptr [edx + 4]
0042b9ad d95804                   fstp dword ptr [eax + 4]
0042b9b0 d94308                   fld dword ptr [ebx + 8]
0042b9b3 d86208                   fsub dword ptr [edx + 8]
0042b9b6 d8c9                     fmul st(1)
0042b9b8 d84208                   fadd dword ptr [edx + 8]
0042b9bb d95808                   fstp dword ptr [eax + 8]
0042b9be d9430c                   fld dword ptr [ebx + 0xc]
0042b9c1 d8620c                   fsub dword ptr [edx + 0xc]
0042b9c4 dec9                     fmulp st(1)
0042b9c6 d8420c                   fadd dword ptr [edx + 0xc]
0042b9c9 d9580c                   fstp dword ptr [eax + 0xc]
0042b9cc 5d                       pop ebp
0042b9cd c20400                   ret 4
