; Analyst label: derive_body_dimensions; export span 0x005206f0..0x00520815
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
005206f0 53                       push ebx
005206f1 51                       push ecx
005206f2 52                       push edx
005206f3 55                       push ebp
005206f4 89e5                     mov ebp, esp
005206f6 83ec3c                   sub esp, 0x3c
005206f9 89c3                     mov ebx, eax
005206fb 31d2                     xor edx, edx
005206fd 8955d4                   mov dword ptr [ebp - 0x2c], edx
00520700 8955f8                   mov dword ptr [ebp - 8], edx
00520703 8955d0                   mov dword ptr [ebp - 0x30], edx
00520706 8955fc                   mov dword ptr [ebp - 4], edx
00520709 8955c8                   mov dword ptr [ebp - 0x38], edx
0052070c 8955d8                   mov dword ptr [ebp - 0x28], edx
0052070f 8b5028                   mov edx, dword ptr [eax + 0x28]
00520712 b901000000               mov ecx, 1
00520717 85d2                     test edx, edx
00520719 0f84a5000000             je 0x5207c4
0052071f 8b02                     mov eax, dword ptr [edx]
00520721 8945f0                   mov dword ptr [ebp - 0x10], eax
00520724 d9ee                     fldz 
00520726 d85df0                   fcomp dword ptr [ebp - 0x10]
00520729 dfe0                     fnstsw ax
0052072b 9e                       sahf 
0052072c 7602                     jbe 0x520730
0052072e 31c9                     xor ecx, ecx
00520730 d945f0                   fld dword ptr [ebp - 0x10]
00520733 d86210                   fsub dword ptr [edx + 0x10]
00520736 d955f0                   fst dword ptr [ebp - 0x10]
00520739 d85dd8                   fcomp dword ptr [ebp - 0x28]
0052073c dfe0                     fnstsw ax
0052073e 9e                       sahf 
0052073f 7306                     jae 0x520747
00520741 8b45f0                   mov eax, dword ptr [ebp - 0x10]
00520744 8945d8                   mov dword ptr [ebp - 0x28], eax
00520747 d902                     fld dword ptr [edx]
00520749 d84210                   fadd dword ptr [edx + 0x10]
0052074c d955e0                   fst dword ptr [ebp - 0x20]
0052074f d85dd4                   fcomp dword ptr [ebp - 0x2c]
00520752 dfe0                     fnstsw ax
00520754 9e                       sahf 
00520755 7606                     jbe 0x52075d
00520757 8b45e0                   mov eax, dword ptr [ebp - 0x20]
0052075a 8945d4                   mov dword ptr [ebp - 0x2c], eax
0052075d d94204                   fld dword ptr [edx + 4]
00520760 d86210                   fsub dword ptr [edx + 0x10]
00520763 d955e4                   fst dword ptr [ebp - 0x1c]
00520766 d85df8                   fcomp dword ptr [ebp - 8]
00520769 dfe0                     fnstsw ax
0052076b 9e                       sahf 
0052076c 7306                     jae 0x520774
0052076e 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
00520771 8945f8                   mov dword ptr [ebp - 8], eax
00520774 d94204                   fld dword ptr [edx + 4]
00520777 d84210                   fadd dword ptr [edx + 0x10]
0052077a d955e8                   fst dword ptr [ebp - 0x18]
0052077d d85dd0                   fcomp dword ptr [ebp - 0x30]
00520780 dfe0                     fnstsw ax
00520782 9e                       sahf 
00520783 7606                     jbe 0x52078b
00520785 8b45e8                   mov eax, dword ptr [ebp - 0x18]
00520788 8945d0                   mov dword ptr [ebp - 0x30], eax
0052078b d94208                   fld dword ptr [edx + 8]
0052078e d86210                   fsub dword ptr [edx + 0x10]
00520791 d955ec                   fst dword ptr [ebp - 0x14]
00520794 d85dfc                   fcomp dword ptr [ebp - 4]
00520797 dfe0                     fnstsw ax
00520799 9e                       sahf 
0052079a 7306                     jae 0x5207a2
0052079c 8b45ec                   mov eax, dword ptr [ebp - 0x14]
0052079f 8945fc                   mov dword ptr [ebp - 4], eax
005207a2 d94208                   fld dword ptr [edx + 8]
005207a5 d84210                   fadd dword ptr [edx + 0x10]
005207a8 d955dc                   fst dword ptr [ebp - 0x24]
005207ab d85dc8                   fcomp dword ptr [ebp - 0x38]
005207ae dfe0                     fnstsw ax
005207b0 9e                       sahf 
005207b1 7606                     jbe 0x5207b9
005207b3 8b45dc                   mov eax, dword ptr [ebp - 0x24]
005207b6 8945c8                   mov dword ptr [ebp - 0x38], eax
005207b9 8b5214                   mov edx, dword ptr [edx + 0x14]
005207bc 85d2                     test edx, edx
005207be 0f855bffffff             jne 0x52071f
005207c4 85c9                     test ecx, ecx
005207c6 7408                     je 0x5207d0
005207c8 d945d4                   fld dword ptr [ebp - 0x2c]
005207cb d9e0                     fchs 
005207cd d95dd8                   fstp dword ptr [ebp - 0x28]
005207d0 d945d4                   fld dword ptr [ebp - 0x2c]
005207d3 d945d0                   fld dword ptr [ebp - 0x30]
005207d6 d945c8                   fld dword ptr [ebp - 0x38]
005207d9 c7435800000000           mov dword ptr [ebx + 0x58], 0
005207e0 d9ca                     fxch st(2)
005207e2 d865d8                   fsub dword ptr [ebp - 0x28]
005207e5 d9c9                     fxch st(1)
005207e7 d865f8                   fsub dword ptr [ebp - 8]
005207ea d9ca                     fxch st(2)
005207ec d865fc                   fsub dword ptr [ebp - 4]
005207ef d9c9                     fxch st(1)
005207f1 d95dc4                   fstp dword ptr [ebp - 0x3c]
005207f4 8b45c4                   mov eax, dword ptr [ebp - 0x3c]
005207f7 d9c9                     fxch st(1)
005207f9 d95df4                   fstp dword ptr [ebp - 0xc]
005207fc 89434c                   mov dword ptr [ebx + 0x4c], eax
005207ff 8b45f4                   mov eax, dword ptr [ebp - 0xc]
00520802 d95dcc                   fstp dword ptr [ebp - 0x34]
00520805 894350                   mov dword ptr [ebx + 0x50], eax
00520808 8b45cc                   mov eax, dword ptr [ebp - 0x34]
0052080b 894354                   mov dword ptr [ebx + 0x54], eax
0052080e 89ec                     mov esp, ebp
00520810 5d                       pop ebp
00520811 5a                       pop edx
00520812 59                       pop ecx
00520813 5b                       pop ebx
00520814 c3                       ret 
