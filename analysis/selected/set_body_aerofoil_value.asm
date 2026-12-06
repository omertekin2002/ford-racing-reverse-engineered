; Analyst label: set_body_aerofoil_value; export span 0x00514140..0x005142c6
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00514140 55                       push ebp
00514141 89e5                     mov ebp, esp
00514143 53                       push ebx
00514144 51                       push ecx
00514145 56                       push esi
00514146 57                       push edi
00514147 83ec4c                   sub esp, 0x4c
0051414a 8b4824                   mov ecx, dword ptr [eax + 0x24]
0051414d 85c9                     test ecx, ecx
0051414f 740b                     je 0x51415c
00514151 3b11                     cmp edx, dword ptr [ecx]
00514153 7416                     je 0x51416b
00514155 8b4978                   mov ecx, dword ptr [ecx + 0x78]
00514158 85c9                     test ecx, ecx
0051415a 75f5                     jne 0x514151
0051415c 31d2                     xor edx, edx
0051415e 89d0                     mov eax, edx
00514160 8d65f0                   lea esp, [ebp - 0x10]
00514163 5f                       pop edi
00514164 5e                       pop esi
00514165 59                       pop ecx
00514166 5b                       pop ebx
00514167 5d                       pop ebp
00514168 c20400                   ret 4
0051416b 8d7128                   lea esi, [ecx + 0x28]
0051416e 8d45b4                   lea eax, [ebp - 0x4c]
00514171 8d7918                   lea edi, [ecx + 0x18]
00514174 89f3                     mov ebx, esi
00514176 89fa                     mov edx, edi
00514178 680000003f               push 0x3f000000
0051417d e80e78f1ff               call 0x42b990
00514182 8d5958                   lea ebx, [ecx + 0x58]
00514185 8d45c4                   lea eax, [ebp - 0x3c]
00514188 8d5168                   lea edx, [ecx + 0x68]
0051418b 680000003f               push 0x3f000000
00514190 e8fb77f1ff               call 0x42b990
00514195 89f2                     mov edx, esi
00514197 89f8                     mov eax, edi
00514199 e89278f1ff               call 0x42ba30
0051419e 8d55c4                   lea edx, [ebp - 0x3c]
005141a1 8d45b4                   lea eax, [ebp - 0x4c]
005141a4 d95ddc                   fstp dword ptr [ebp - 0x24]
005141a7 e88478f1ff               call 0x42ba30
005141ac d94508                   fld dword ptr [ebp + 8]
005141af d8057cfe5700             fadd dword ptr [0x57fe7c]
005141b5 83ec04                   sub esp, 4
005141b8 d91c24                   fstp dword ptr [esp]
005141bb 8d4108                   lea eax, [ecx + 8]
005141be 6a00                     push 0
005141c0 d95dd4                   fstp dword ptr [ebp - 0x2c]
005141c3 e8186ef1ff               call 0x42afe0
005141c8 ff7508                   push dword ptr [ebp + 8]
005141cb 8d45a4                   lea eax, [ebp - 0x5c]
005141ce 6a00                     push 0
005141d0 e80b6ef1ff               call 0x42afe0
005141d5 d945a4                   fld dword ptr [ebp - 0x5c]
005141d8 d84dd4                   fmul dword ptr [ebp - 0x2c]
005141db d945a8                   fld dword ptr [ebp - 0x58]
005141de d84dd4                   fmul dword ptr [ebp - 0x2c]
005141e1 d945ac                   fld dword ptr [ebp - 0x54]
005141e4 d84dd4                   fmul dword ptr [ebp - 0x2c]
005141e7 d945b0                   fld dword ptr [ebp - 0x50]
005141ea d84dd4                   fmul dword ptr [ebp - 0x2c]
005141ed 8d55a4                   lea edx, [ebp - 0x5c]
005141f0 d94118                   fld dword ptr [ecx + 0x18]
005141f3 d86128                   fsub dword ptr [ecx + 0x28]
005141f6 8d45a4                   lea eax, [ebp - 0x5c]
005141f9 d95da4                   fstp dword ptr [ebp - 0x5c]
005141fc d9411c                   fld dword ptr [ecx + 0x1c]
005141ff d9cc                     fxch st(4)
00514201 d845c4                   fadd dword ptr [ebp - 0x3c]
00514204 d9cb                     fxch st(3)
00514206 d845c8                   fadd dword ptr [ebp - 0x38]
00514209 d9ca                     fxch st(2)
0051420b d845cc                   fadd dword ptr [ebp - 0x34]
0051420e d9c9                     fxch st(1)
00514210 d845d0                   fadd dword ptr [ebp - 0x30]
00514213 d9cb                     fxch st(3)
00514215 d95de0                   fstp dword ptr [ebp - 0x20]
00514218 d9cb                     fxch st(3)
0051421a d8612c                   fsub dword ptr [ecx + 0x2c]
0051421d d9c9                     fxch st(1)
0051421f d95de8                   fstp dword ptr [ebp - 0x18]
00514222 d95da8                   fstp dword ptr [ebp - 0x58]
00514225 d94120                   fld dword ptr [ecx + 0x20]
00514228 d86130                   fsub dword ptr [ecx + 0x30]
0051422b d9ca                     fxch st(2)
0051422d d95dec                   fstp dword ptr [ebp - 0x14]
00514230 d9c9                     fxch st(1)
00514232 d95dac                   fstp dword ptr [ebp - 0x54]
00514235 d94124                   fld dword ptr [ecx + 0x24]
00514238 d86134                   fsub dword ptr [ecx + 0x34]
0051423b d9c9                     fxch st(1)
0051423d d95de4                   fstp dword ptr [ebp - 0x1c]
00514240 d95db0                   fstp dword ptr [ebp - 0x50]
00514243 e88874f1ff               call 0x42b6d0
00514248 d945dc                   fld dword ptr [ebp - 0x24]
0051424b d80d80fe5700             fmul dword ptr [0x57fe80]
00514251 d945a4                   fld dword ptr [ebp - 0x5c]
00514254 d8c9                     fmul st(1)
00514256 d845e0                   fadd dword ptr [ebp - 0x20]
00514259 d95938                   fstp dword ptr [ecx + 0x38]
0051425c d945a8                   fld dword ptr [ebp - 0x58]
0051425f d8c9                     fmul st(1)
00514261 d845e8                   fadd dword ptr [ebp - 0x18]
00514264 d9593c                   fstp dword ptr [ecx + 0x3c]
00514267 d945ac                   fld dword ptr [ebp - 0x54]
0051426a d8c9                     fmul st(1)
0051426c d845ec                   fadd dword ptr [ebp - 0x14]
0051426f d95940                   fstp dword ptr [ecx + 0x40]
00514272 d84db0                   fmul dword ptr [ebp - 0x50]
00514275 d945dc                   fld dword ptr [ebp - 0x24]
00514278 d9c9                     fxch st(1)
0051427a d845e4                   fadd dword ptr [ebp - 0x1c]
0051427d d9c9                     fxch st(1)
0051427f d80d84fe5700             fmul dword ptr [0x57fe84]
00514285 d9c9                     fxch st(1)
00514287 d95944                   fstp dword ptr [ecx + 0x44]
0051428a d945a4                   fld dword ptr [ebp - 0x5c]
0051428d d8c9                     fmul st(1)
0051428f d845e0                   fadd dword ptr [ebp - 0x20]
00514292 d95948                   fstp dword ptr [ecx + 0x48]
00514295 d945a8                   fld dword ptr [ebp - 0x58]
00514298 d8c9                     fmul st(1)
0051429a d845e8                   fadd dword ptr [ebp - 0x18]
0051429d d9594c                   fstp dword ptr [ecx + 0x4c]
005142a0 d945ac                   fld dword ptr [ebp - 0x54]
005142a3 d8c9                     fmul st(1)
005142a5 d845ec                   fadd dword ptr [ebp - 0x14]
005142a8 d95950                   fstp dword ptr [ecx + 0x50]
005142ab d84db0                   fmul dword ptr [ebp - 0x50]
005142ae d845e4                   fadd dword ptr [ebp - 0x1c]
005142b1 ba01000000               mov edx, 1
005142b6 d95954                   fstp dword ptr [ecx + 0x54]
005142b9 89d0                     mov eax, edx
005142bb 8d65f0                   lea esp, [ebp - 0x10]
005142be 5f                       pop edi
005142bf 5e                       pop esi
005142c0 59                       pop ecx
005142c1 5b                       pop ebx
005142c2 5d                       pop ebp
005142c3 c20400                   ret 4
