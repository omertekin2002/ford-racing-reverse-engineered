; Analyst label: copy_body_record; export span 0x00520090..0x005202ad
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00520090 55                       push ebp
00520091 89e5                     mov ebp, esp
00520093 53                       push ebx
00520094 51                       push ecx
00520095 56                       push esi
00520096 57                       push edi
00520097 83ec08                   sub esp, 8
0052009a 8945e8                   mov dword ptr [ebp - 0x18], eax
0052009d 8955ec                   mov dword ptr [ebp - 0x14], edx
005200a0 83782400                 cmp dword ptr [eax + 0x24], 0
005200a4 0f8500010000             jne 0x5201aa
005200aa 8b45ec                   mov eax, dword ptr [ebp - 0x14]
005200ad 8b7024                   mov esi, dword ptr [eax + 0x24]
005200b0 85f6                     test esi, esi
005200b2 0f84f2000000             je 0x5201aa
005200b8 31ff                     xor edi, edi
005200ba b808000000               mov eax, 8
005200bf ba7c000000               mov edx, 0x7c
005200c4 89fb                     mov ebx, edi
005200c6 e8b58efdff               call 0x4f8f80
005200cb e810b6eeff               call 0x40b6e0
005200d0 bb7c000000               mov ebx, 0x7c
005200d5 89fa                     mov edx, edi
005200d7 89c1                     mov ecx, eax
005200d9 e8b2450100               call 0x534690
005200de 8b06                     mov eax, dword ptr [esi]
005200e0 8901                     mov dword ptr [ecx], eax
005200e2 d94638                   fld dword ptr [esi + 0x38]
005200e5 8b45e8                   mov eax, dword ptr [ebp - 0x18]
005200e8 d95938                   fstp dword ptr [ecx + 0x38]
005200eb 8b563c                   mov edx, dword ptr [esi + 0x3c]
005200ee 89513c                   mov dword ptr [ecx + 0x3c], edx
005200f1 8b5640                   mov edx, dword ptr [esi + 0x40]
005200f4 895140                   mov dword ptr [ecx + 0x40], edx
005200f7 8b5644                   mov edx, dword ptr [esi + 0x44]
005200fa 895144                   mov dword ptr [ecx + 0x44], edx
005200fd 8b5638                   mov edx, dword ptr [esi + 0x38]
00520100 895118                   mov dword ptr [ecx + 0x18], edx
00520103 8b563c                   mov edx, dword ptr [esi + 0x3c]
00520106 89511c                   mov dword ptr [ecx + 0x1c], edx
00520109 8b5640                   mov edx, dword ptr [esi + 0x40]
0052010c 895120                   mov dword ptr [ecx + 0x20], edx
0052010f 8b5644                   mov edx, dword ptr [esi + 0x44]
00520112 895124                   mov dword ptr [ecx + 0x24], edx
00520115 8b5648                   mov edx, dword ptr [esi + 0x48]
00520118 895148                   mov dword ptr [ecx + 0x48], edx
0052011b 8b564c                   mov edx, dword ptr [esi + 0x4c]
0052011e 89514c                   mov dword ptr [ecx + 0x4c], edx
00520121 8b5650                   mov edx, dword ptr [esi + 0x50]
00520124 895150                   mov dword ptr [ecx + 0x50], edx
00520127 8b5654                   mov edx, dword ptr [esi + 0x54]
0052012a 895154                   mov dword ptr [ecx + 0x54], edx
0052012d 8b5648                   mov edx, dword ptr [esi + 0x48]
00520130 895128                   mov dword ptr [ecx + 0x28], edx
00520133 8b564c                   mov edx, dword ptr [esi + 0x4c]
00520136 89512c                   mov dword ptr [ecx + 0x2c], edx
00520139 8b5650                   mov edx, dword ptr [esi + 0x50]
0052013c 895130                   mov dword ptr [ecx + 0x30], edx
0052013f 8b5654                   mov edx, dword ptr [esi + 0x54]
00520142 895134                   mov dword ptr [ecx + 0x34], edx
00520145 8b5668                   mov edx, dword ptr [esi + 0x68]
00520148 895168                   mov dword ptr [ecx + 0x68], edx
0052014b 8b566c                   mov edx, dword ptr [esi + 0x6c]
0052014e 89516c                   mov dword ptr [ecx + 0x6c], edx
00520151 8b5670                   mov edx, dword ptr [esi + 0x70]
00520154 895170                   mov dword ptr [ecx + 0x70], edx
00520157 8b5674                   mov edx, dword ptr [esi + 0x74]
0052015a 895174                   mov dword ptr [ecx + 0x74], edx
0052015d 8b5658                   mov edx, dword ptr [esi + 0x58]
00520160 895158                   mov dword ptr [ecx + 0x58], edx
00520163 8b565c                   mov edx, dword ptr [esi + 0x5c]
00520166 89515c                   mov dword ptr [ecx + 0x5c], edx
00520169 8b5660                   mov edx, dword ptr [esi + 0x60]
0052016c 895160                   mov dword ptr [ecx + 0x60], edx
0052016f 8b5664                   mov edx, dword ptr [esi + 0x64]
00520172 895164                   mov dword ptr [ecx + 0x64], edx
00520175 8b5608                   mov edx, dword ptr [esi + 8]
00520178 895108                   mov dword ptr [ecx + 8], edx
0052017b 8b560c                   mov edx, dword ptr [esi + 0xc]
0052017e 89510c                   mov dword ptr [ecx + 0xc], edx
00520181 8b5610                   mov edx, dword ptr [esi + 0x10]
00520184 895110                   mov dword ptr [ecx + 0x10], edx
00520187 8b5614                   mov edx, dword ptr [esi + 0x14]
0052018a 895114                   mov dword ptr [ecx + 0x14], edx
0052018d 8b5604                   mov edx, dword ptr [esi + 4]
00520190 895104                   mov dword ptr [ecx + 4], edx
00520193 8b4024                   mov eax, dword ptr [eax + 0x24]
00520196 894178                   mov dword ptr [ecx + 0x78], eax
00520199 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0052019c 894824                   mov dword ptr [eax + 0x24], ecx
0052019f 8b7678                   mov esi, dword ptr [esi + 0x78]
005201a2 85f6                     test esi, esi
005201a4 0f8510ffffff             jne 0x5200ba
005201aa 8b45ec                   mov eax, dword ptr [ebp - 0x14]
005201ad 8b55e8                   mov edx, dword ptr [ebp - 0x18]
005201b0 8b75ec                   mov esi, dword ptr [ebp - 0x14]
005201b3 b90c000000               mov ecx, 0xc
005201b8 83c62c                   add esi, 0x2c
005201bb 8a401c                   mov al, byte ptr [eax + 0x1c]
005201be 8d7a2c                   lea edi, [edx + 0x2c]
005201c1 88421c                   mov byte ptr [edx + 0x1c], al
005201c4 57                       push edi
005201c5 89c8                     mov eax, ecx
005201c7 c1e902                   shr ecx, 2
005201ca f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
005201cc 8ac8                     mov cl, al
005201ce 80e103                   and cl, 3
005201d1 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005201d3 5f                       pop edi
005201d4 d9ee                     fldz 
005201d6 d85a3c                   fcomp dword ptr [edx + 0x3c]
005201d9 dfe0                     fnstsw ax
005201db 9e                       sahf 
005201dc 7326                     jae 0x520204
005201de 8b45ec                   mov eax, dword ptr [ebp - 0x14]
005201e1 83ec08                   sub esp, 8
005201e4 d9403c                   fld dword ptr [eax + 0x3c]
005201e7 dd1c24                   fstp qword ptr [esp]
005201ea 83ec08                   sub esp, 8
005201ed 8d4201                   lea eax, [edx + 1]
005201f0 d9423c                   fld dword ptr [edx + 0x3c]
005201f3 dd1c24                   fstp qword ptr [esp]
005201f6 50                       push eax
005201f7 6818175800               push 0x581718
005201fc e8ff93fdff               call 0x4f9600
00520201 83c418                   add esp, 0x18
00520204 8b45ec                   mov eax, dword ptr [ebp - 0x14]
00520207 d9403c                   fld dword ptr [eax + 0x3c]
0052020a 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0052020d d9ee                     fldz 
0052020f d9c9                     fxch st(1)
00520211 d9583c                   fstp dword ptr [eax + 0x3c]
00520214 d85840                   fcomp dword ptr [eax + 0x40]
00520217 dfe0                     fnstsw ax
00520219 9e                       sahf 
0052021a 7327                     jae 0x520243
0052021c 8b45ec                   mov eax, dword ptr [ebp - 0x14]
0052021f 83ec08                   sub esp, 8
00520222 d94040                   fld dword ptr [eax + 0x40]
00520225 dd1c24                   fstp qword ptr [esp]
00520228 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0052022b 83ec08                   sub esp, 8
0052022e d94040                   fld dword ptr [eax + 0x40]
00520231 40                       inc eax
00520232 dd1c24                   fstp qword ptr [esp]
00520235 50                       push eax
00520236 6864175800               push 0x581764
0052023b e8c093fdff               call 0x4f9600
00520240 83c418                   add esp, 0x18
00520243 8b45ec                   mov eax, dword ptr [ebp - 0x14]
00520246 d94040                   fld dword ptr [eax + 0x40]
00520249 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0052024c d95840                   fstp dword ptr [eax + 0x40]
0052024f 8b45ec                   mov eax, dword ptr [ebp - 0x14]
00520252 8b55e8                   mov edx, dword ptr [ebp - 0x18]
00520255 8b4070                   mov eax, dword ptr [eax + 0x70]
00520258 8d725c                   lea esi, [edx + 0x5c]
0052025b 894270                   mov dword ptr [edx + 0x70], eax
0052025e 8b45ec                   mov eax, dword ptr [ebp - 0x14]
00520261 89f7                     mov edi, esi
00520263 8b484c                   mov ecx, dword ptr [eax + 0x4c]
00520266 894a4c                   mov dword ptr [edx + 0x4c], ecx
00520269 8b4850                   mov ecx, dword ptr [eax + 0x50]
0052026c 894a50                   mov dword ptr [edx + 0x50], ecx
0052026f 8b4854                   mov ecx, dword ptr [eax + 0x54]
00520272 894a54                   mov dword ptr [edx + 0x54], ecx
00520275 8b4858                   mov ecx, dword ptr [eax + 0x58]
00520278 894a58                   mov dword ptr [edx + 0x58], ecx
0052027b 29c9                     sub ecx, ecx
0052027d 49                       dec ecx
0052027e 31c0                     xor eax, eax
00520280 f2ae                     repne scasb al, byte ptr es:[edi]
00520282 f7d1                     not ecx
00520284 49                       dec ecx
00520285 85c9                     test ecx, ecx
00520287 7409                     je 0x520292
00520289 8d65f0                   lea esp, [ebp - 0x10]
0052028c 5f                       pop edi
0052028d 5e                       pop esi
0052028e 59                       pop ecx
0052028f 5b                       pop ebx
00520290 5d                       pop ebp
00520291 c3                       ret 
00520292 8b5dec                   mov ebx, dword ptr [ebp - 0x14]
00520295 ba14000000               mov edx, 0x14
0052029a 89f0                     mov eax, esi
0052029c 83c35c                   add ebx, 0x5c
0052029f e87c18eeff               call 0x401b20
005202a4 8d65f0                   lea esp, [ebp - 0x10]
005202a7 5f                       pop edi
005202a8 5e                       pop esi
005202a9 59                       pop ecx
005202aa 5b                       pop ebx
005202ab 5d                       pop ebp
005202ac c3                       ret 
