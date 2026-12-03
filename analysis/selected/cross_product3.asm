; Analyst label: cross_product3; export span 0x0042b950..0x0042b986
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042b950 d94204                   fld dword ptr [edx + 4]
0042b953 d84b08                   fmul dword ptr [ebx + 8]
0042b956 d94304                   fld dword ptr [ebx + 4]
0042b959 d84a08                   fmul dword ptr [edx + 8]
0042b95c dee9                     fsubp st(1)
0042b95e d918                     fstp dword ptr [eax]
0042b960 d94208                   fld dword ptr [edx + 8]
0042b963 d80b                     fmul dword ptr [ebx]
0042b965 d94308                   fld dword ptr [ebx + 8]
0042b968 d80a                     fmul dword ptr [edx]
0042b96a dee9                     fsubp st(1)
0042b96c d95804                   fstp dword ptr [eax + 4]
0042b96f d902                     fld dword ptr [edx]
0042b971 d84b04                   fmul dword ptr [ebx + 4]
0042b974 d903                     fld dword ptr [ebx]
0042b976 d84a04                   fmul dword ptr [edx + 4]
0042b979 dee9                     fsubp st(1)
0042b97b c7400c00000000           mov dword ptr [eax + 0xc], 0
0042b982 d95808                   fstp dword ptr [eax + 8]
0042b985 c3                       ret 
