; Analyst label: load_body_database; export span 0x0051f8d0..0x0052002a
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0051f8d0 55                       push ebp
0051f8d1 89e5                     mov ebp, esp
0051f8d3 53                       push ebx
0051f8d4 51                       push ecx
0051f8d5 52                       push edx
0051f8d6 56                       push esi
0051f8d7 57                       push edi
0051f8d8 81ec90000000             sub esp, 0x90
0051f8de b808000000               mov eax, 8
0051f8e3 31d2                     xor edx, edx
0051f8e5 31db                     xor ebx, ebx
0051f8e7 31c9                     xor ecx, ecx
0051f8e9 8915b4735900             mov dword ptr [0x5973b4], edx
0051f8ef ba78b40000               mov edx, 0xb478
0051f8f4 e88796fdff               call 0x4f8f80
0051f8f9 e8e2bdeeff               call 0x40b6e0
0051f8fe bb78b40000               mov ebx, 0xb478
0051f903 31d2                     xor edx, edx
0051f905 a3b8735900               mov dword ptr [0x5973b8], eax
0051f90a e8814d0100               call 0x534690
0051f90f b808000000               mov eax, 8
0051f914 bae03d0000               mov edx, 0x3de0
0051f919 890dbc735900             mov dword ptr [0x5973bc], ecx
0051f91f 31db                     xor ebx, ebx
0051f921 e85a96fdff               call 0x4f8f80
0051f926 e8b5bdeeff               call 0x40b6e0
0051f92b bbe03d0000               mov ebx, 0x3de0
0051f930 31d2                     xor edx, edx
0051f932 a3c0735900               mov dword ptr [0x5973c0], eax
0051f937 e8544d0100               call 0x534690
0051f93c 51                       push ecx
0051f93d 51                       push ecx
0051f93e bb60005200               mov ebx, 0x520060
0051f943 51                       push ecx
0051f944 ba78000000               mov edx, 0x78
0051f949 b8ac165800               mov eax, 0x5816ac
0051f94e e8fdf3f0ff               call 0x42ed50
0051f953 686b010000               push 0x16b
0051f958 b9944d5900               mov ecx, 0x594d94
0051f95d babc165800               mov edx, 0x5816bc
0051f962 a3b0735900               mov dword ptr [0x5973b0], eax
0051f967 31db                     xor ebx, ebx
0051f969 b808000000               mov eax, 8
0051f96e 895dd4                   mov dword ptr [ebp - 0x2c], ebx
0051f971 895de4                   mov dword ptr [ebp - 0x1c], ebx
0051f974 e83796fdff               call 0x4f8fb0
0051f979 8b7804                   mov edi, dword ptr [eax + 4]
0051f97c 8945e8                   mov dword ptr [ebp - 0x18], eax
0051f97f 85ff                     test edi, edi
0051f981 0f8478060000             je 0x51ffff
0051f987 c745ac0000ffff           mov dword ptr [ebp - 0x54], 0xffff0000
0051f98e ba02000000               mov edx, 2
0051f993 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051f996 e895ebf0ff               call 0x42e530
0051f99b 89c6                     mov esi, eax
0051f99d 3d90000000               cmp eax, 0x90
0051f9a2 7d33                     jge 0x51f9d7
0051f9a4 83f803                   cmp eax, 3
0051f9a7 0f8db4010000             jge 0x51fb61
0051f9ad 83f8f2                   cmp eax, -0xe
0051f9b0 0f8da8050000             jge 0x51ff5e
0051f9b6 bac4010000               mov edx, 0x1c4
0051f9bb b8cc165800               mov eax, 0x5816cc
0051f9c0 31db                     xor ebx, ebx
0051f9c2 e8b9abeeff               call 0x40a580
0051f9c7 56                       push esi
0051f9c8 68f0165800               push 0x5816f0
0051f9cd e86eaceeff               call 0x40a640
0051f9d2 83c408                   add esp, 8
0051f9d5 ebb7                     jmp 0x51f98e
0051f9d7 7f0f                     jg 0x51f9e8
0051f9d9 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051f9dc 8b55e4                   mov edx, dword ptr [ebp - 0x1c]
0051f9df e82cecf0ff               call 0x42e610
0051f9e4 8802                     mov byte ptr [edx], al
0051f9e6 eba6                     jmp 0x51f98e
0051f9e8 3db5000000               cmp eax, 0xb5
0051f9ed 7d42                     jge 0x51fa31
0051f9ef 3d9c000000               cmp eax, 0x9c
0051f9f4 7cc0                     jl 0x51f9b6
0051f9f6 0f8fbd000000             jg 0x51fab9
0051f9fc bb14000000               mov ebx, 0x14
0051fa01 8d955cffffff             lea edx, [ebp - 0xa4]
0051fa07 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fa0a e8b1edf0ff               call 0x42e7c0
0051fa0f 8d855cffffff             lea eax, [ebp - 0xa4]
0051fa15 e896080000               call 0x5202b0
0051fa1a 89c1                     mov ecx, eax
0051fa1c 89c2                     mov edx, eax
0051fa1e 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fa21 e86a060000               call 0x520090
0051fa26 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fa29 894818                   mov dword ptr [eax + 0x18], ecx
0051fa2c e95dffffff               jmp 0x51f98e
0051fa31 7f13                     jg 0x51fa46
0051fa33 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fa36 e845ecf0ff               call 0x42e680
0051fa3b 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fa3e d9583c                   fstp dword ptr [eax + 0x3c]
0051fa41 e948ffffff               jmp 0x51f98e
0051fa46 3dc9000000               cmp eax, 0xc9
0051fa4b 7d1e                     jge 0x51fa6b
0051fa4d 3db6000000               cmp eax, 0xb6
0051fa52 0f855effffff             jne 0x51f9b6
0051fa58 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fa5b e820ecf0ff               call 0x42e680
0051fa60 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fa63 d95840                   fstp dword ptr [eax + 0x40]
0051fa66 e923ffffff               jmp 0x51f98e
0051fa6b 7f2e                     jg 0x51fa9b
0051fa6d bb14000000               mov ebx, 0x14
0051fa72 8d9570ffffff             lea edx, [ebp - 0x90]
0051fa78 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fa7b e840edf0ff               call 0x42e7c0
0051fa80 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fa83 8d9d70ffffff             lea ebx, [ebp - 0x90]
0051fa89 ba14000000               mov edx, 0x14
0051fa8e 83c05c                   add eax, 0x5c
0051fa91 e88a20eeff               call 0x401b20
0051fa96 e9f3feffff               jmp 0x51f98e
0051fa9b 3dcf000000               cmp eax, 0xcf
0051faa0 0f8510ffffff             jne 0x51f9b6
0051faa6 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051faa9 8b55e4                   mov edx, dword ptr [ebp - 0x1c]
0051faac e85febf0ff               call 0x42e610
0051fab1 88421c                   mov byte ptr [edx + 0x1c], al
0051fab4 e9d5feffff               jmp 0x51f98e
0051fab9 3da8000000               cmp eax, 0xa8
0051fabe 0f85f2feffff             jne 0x51f9b6
0051fac4 8b15b4735900             mov edx, dword ptr [0x5973b4]
0051faca 6bca1c                   imul ecx, edx, 0x1c
0051facd a1b8735900               mov eax, dword ptr [0x5973b8]
0051fad2 8d5a01                   lea ebx, [edx + 1]
0051fad5 01c1                     add ecx, eax
0051fad7 891db4735900             mov dword ptr [0x5973b4], ebx
0051fadd 89c8                     mov eax, ecx
0051fadf 31d2                     xor edx, edx
0051fae1 bb1c000000               mov ebx, 0x1c
0051fae6 e8a54b0100               call 0x534690
0051faeb bb08000000               mov ebx, 8
0051faf0 ba38315900               mov edx, 0x593138
0051faf5 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051faf8 e823edf0ff               call 0x42e820
0051fafd 8901                     mov dword ptr [ecx], eax
0051faff 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fb02 e879ebf0ff               call 0x42e680
0051fb07 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fb0a d95914                   fstp dword ptr [ecx + 0x14]
0051fb0d e86eebf0ff               call 0x42e680
0051fb12 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fb15 d95db4                   fstp dword ptr [ebp - 0x4c]
0051fb18 e863ebf0ff               call 0x42e680
0051fb1d 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fb20 d95dbc                   fstp dword ptr [ebp - 0x44]
0051fb23 e858ebf0ff               call 0x42e680
0051fb28 8b45b4                   mov eax, dword ptr [ebp - 0x4c]
0051fb2b 894104                   mov dword ptr [ecx + 4], eax
0051fb2e 8b45bc                   mov eax, dword ptr [ebp - 0x44]
0051fb31 d95db8                   fstp dword ptr [ebp - 0x48]
0051fb34 894108                   mov dword ptr [ecx + 8], eax
0051fb37 8b45b8                   mov eax, dword ptr [ebp - 0x48]
0051fb3a 89410c                   mov dword ptr [ecx + 0xc], eax
0051fb3d 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fb40 c7411000000000           mov dword ptr [ecx + 0x10], 0
0051fb47 8b4020                   mov eax, dword ptr [eax + 0x20]
0051fb4a 894118                   mov dword ptr [ecx + 0x18], eax
0051fb4d 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fb50 894820                   mov dword ptr [eax + 0x20], ecx
0051fb53 d94114                   fld dword ptr [ecx + 0x14]
0051fb56 d84044                   fadd dword ptr [eax + 0x44]
0051fb59 d95844                   fstp dword ptr [eax + 0x44]
0051fb5c e92dfeffff               jmp 0x51f98e
0051fb61 0f8fbe020000             jg 0x51fe25
0051fb67 b808000000               mov eax, 8
0051fb6c ba7c000000               mov edx, 0x7c
0051fb71 31db                     xor ebx, ebx
0051fb73 e80894fdff               call 0x4f8f80
0051fb78 e863bbeeff               call 0x40b6e0
0051fb7d bb7c000000               mov ebx, 0x7c
0051fb82 89c6                     mov esi, eax
0051fb84 31d2                     xor edx, edx
0051fb86 89c1                     mov ecx, eax
0051fb88 e8034b0100               call 0x534690
0051fb8d ba02000000               mov edx, 2
0051fb92 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fb95 bb0e000000               mov ebx, 0xe
0051fb9a e891e9f0ff               call 0x42e530
0051fb9f ba58315900               mov edx, 0x593158
0051fba4 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fba7 e874ecf0ff               call 0x42e820
0051fbac ba02000000               mov edx, 2
0051fbb1 8906                     mov dword ptr [esi], eax
0051fbb3 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fbb6 e875e9f0ff               call 0x42e530
0051fbbb 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fbbe e8bdeaf0ff               call 0x42e680
0051fbc3 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fbc6 d95da4                   fstp dword ptr [ebp - 0x5c]
0051fbc9 e8b2eaf0ff               call 0x42e680
0051fbce 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fbd1 d95da8                   fstp dword ptr [ebp - 0x58]
0051fbd4 e8a7eaf0ff               call 0x42e680
0051fbd9 8b45a4                   mov eax, dword ptr [ebp - 0x5c]
0051fbdc c7464400000000           mov dword ptr [esi + 0x44], 0
0051fbe3 894638                   mov dword ptr [esi + 0x38], eax
0051fbe6 8b45a8                   mov eax, dword ptr [ebp - 0x58]
0051fbe9 d95da8                   fstp dword ptr [ebp - 0x58]
0051fbec 89463c                   mov dword ptr [esi + 0x3c], eax
0051fbef 8b45a8                   mov eax, dword ptr [ebp - 0x58]
0051fbf2 894640                   mov dword ptr [esi + 0x40], eax
0051fbf5 8d7e18                   lea edi, [esi + 0x18]
0051fbf8 8d7638                   lea esi, [esi + 0x38]
0051fbfb ba02000000               mov edx, 2
0051fc00 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc03 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc04 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc05 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc06 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc07 e824e9f0ff               call 0x42e530
0051fc0c 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc0f e86ceaf0ff               call 0x42e680
0051fc14 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc17 d95de0                   fstp dword ptr [ebp - 0x20]
0051fc1a e861eaf0ff               call 0x42e680
0051fc1f 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc22 d95dd8                   fstp dword ptr [ebp - 0x28]
0051fc25 e856eaf0ff               call 0x42e680
0051fc2a 8b45e0                   mov eax, dword ptr [ebp - 0x20]
0051fc2d c7415400000000           mov dword ptr [ecx + 0x54], 0
0051fc34 894148                   mov dword ptr [ecx + 0x48], eax
0051fc37 8b45d8                   mov eax, dword ptr [ebp - 0x28]
0051fc3a d95ddc                   fstp dword ptr [ebp - 0x24]
0051fc3d 89414c                   mov dword ptr [ecx + 0x4c], eax
0051fc40 8b45dc                   mov eax, dword ptr [ebp - 0x24]
0051fc43 894150                   mov dword ptr [ecx + 0x50], eax
0051fc46 8d7928                   lea edi, [ecx + 0x28]
0051fc49 8d7148                   lea esi, [ecx + 0x48]
0051fc4c ba02000000               mov edx, 2
0051fc51 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc54 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc55 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc56 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc57 a5                       movsd dword ptr es:[edi], dword ptr [esi]
0051fc58 e8d3e8f0ff               call 0x42e530
0051fc5d 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc60 e81beaf0ff               call 0x42e680
0051fc65 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc68 d95de0                   fstp dword ptr [ebp - 0x20]
0051fc6b e810eaf0ff               call 0x42e680
0051fc70 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc73 d95dd8                   fstp dword ptr [ebp - 0x28]
0051fc76 e805eaf0ff               call 0x42e680
0051fc7b 8b45e0                   mov eax, dword ptr [ebp - 0x20]
0051fc7e 894158                   mov dword ptr [ecx + 0x58], eax
0051fc81 8b45d8                   mov eax, dword ptr [ebp - 0x28]
0051fc84 d95ddc                   fstp dword ptr [ebp - 0x24]
0051fc87 89415c                   mov dword ptr [ecx + 0x5c], eax
0051fc8a 8b45dc                   mov eax, dword ptr [ebp - 0x24]
0051fc8d ba02000000               mov edx, 2
0051fc92 894160                   mov dword ptr [ecx + 0x60], eax
0051fc95 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fc98 c7416400000000           mov dword ptr [ecx + 0x64], 0
0051fc9f e88ce8f0ff               call 0x42e530
0051fca4 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fca7 e8d4e9f0ff               call 0x42e680
0051fcac 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fcaf d95de0                   fstp dword ptr [ebp - 0x20]
0051fcb2 e8c9e9f0ff               call 0x42e680
0051fcb7 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fcba d95dd8                   fstp dword ptr [ebp - 0x28]
0051fcbd e8bee9f0ff               call 0x42e680
0051fcc2 d95ddc                   fstp dword ptr [ebp - 0x24]
0051fcc5 8b45e0                   mov eax, dword ptr [ebp - 0x20]
0051fcc8 c7417400000000           mov dword ptr [ecx + 0x74], 0
0051fccf 894168                   mov dword ptr [ecx + 0x68], eax
0051fcd2 8b45d8                   mov eax, dword ptr [ebp - 0x28]
0051fcd5 d94148                   fld dword ptr [ecx + 0x48]
0051fcd8 89416c                   mov dword ptr [ecx + 0x6c], eax
0051fcdb 8b45dc                   mov eax, dword ptr [ebp - 0x24]
0051fcde d86138                   fsub dword ptr [ecx + 0x38]
0051fce1 894170                   mov dword ptr [ecx + 0x70], eax
0051fce4 d95d94                   fstp dword ptr [ebp - 0x6c]
0051fce7 d9414c                   fld dword ptr [ecx + 0x4c]
0051fcea d8613c                   fsub dword ptr [ecx + 0x3c]
0051fced d95d98                   fstp dword ptr [ebp - 0x68]
0051fcf0 d94150                   fld dword ptr [ecx + 0x50]
0051fcf3 d86140                   fsub dword ptr [ecx + 0x40]
0051fcf6 8d5594                   lea edx, [ebp - 0x6c]
0051fcf9 d95d9c                   fstp dword ptr [ebp - 0x64]
0051fcfc d94154                   fld dword ptr [ecx + 0x54]
0051fcff d86144                   fsub dword ptr [ecx + 0x44]
0051fd02 8d4594                   lea eax, [ebp - 0x6c]
0051fd05 d95da0                   fstp dword ptr [ebp - 0x60]
0051fd08 e883b9f0ff               call 0x42b690
0051fd0d d94168                   fld dword ptr [ecx + 0x68]
0051fd10 d86138                   fsub dword ptr [ecx + 0x38]
0051fd13 d95d84                   fstp dword ptr [ebp - 0x7c]
0051fd16 d9416c                   fld dword ptr [ecx + 0x6c]
0051fd19 d8613c                   fsub dword ptr [ecx + 0x3c]
0051fd1c 8d5d84                   lea ebx, [ebp - 0x7c]
0051fd1f d95d88                   fstp dword ptr [ebp - 0x78]
0051fd22 d94170                   fld dword ptr [ecx + 0x70]
0051fd25 d86140                   fsub dword ptr [ecx + 0x40]
0051fd28 8d5584                   lea edx, [ebp - 0x7c]
0051fd2b d95d8c                   fstp dword ptr [ebp - 0x74]
0051fd2e d94174                   fld dword ptr [ecx + 0x74]
0051fd31 d86144                   fsub dword ptr [ecx + 0x44]
0051fd34 8d4584                   lea eax, [ebp - 0x7c]
0051fd37 d95d90                   fstp dword ptr [ebp - 0x70]
0051fd3a e851b9f0ff               call 0x42b690
0051fd3f 8d5594                   lea edx, [ebp - 0x6c]
0051fd42 8d4108                   lea eax, [ecx + 8]
0051fd45 e806bcf0ff               call 0x42b950
0051fd4a d94168                   fld dword ptr [ecx + 0x68]
0051fd4d d86138                   fsub dword ptr [ecx + 0x38]
0051fd50 d95d84                   fstp dword ptr [ebp - 0x7c]
0051fd53 d9416c                   fld dword ptr [ecx + 0x6c]
0051fd56 d8613c                   fsub dword ptr [ecx + 0x3c]
0051fd59 d95d88                   fstp dword ptr [ebp - 0x78]
0051fd5c d94170                   fld dword ptr [ecx + 0x70]
0051fd5f d86140                   fsub dword ptr [ecx + 0x40]
0051fd62 31f6                     xor esi, esi
0051fd64 d95d8c                   fstp dword ptr [ebp - 0x74]
0051fd67 d94174                   fld dword ptr [ecx + 0x74]
0051fd6a d86144                   fsub dword ptr [ecx + 0x44]
0051fd6d 8d4584                   lea eax, [ebp - 0x7c]
0051fd70 d95d90                   fstp dword ptr [ebp - 0x70]
0051fd73 897584                   mov dword ptr [ebp - 0x7c], esi
0051fd76 e8b5baf0ff               call 0x42b830
0051fd7b d94158                   fld dword ptr [ecx + 0x58]
0051fd7e d86148                   fsub dword ptr [ecx + 0x48]
0051fd81 d95d84                   fstp dword ptr [ebp - 0x7c]
0051fd84 d9415c                   fld dword ptr [ecx + 0x5c]
0051fd87 d8614c                   fsub dword ptr [ecx + 0x4c]
0051fd8a d95d88                   fstp dword ptr [ebp - 0x78]
0051fd8d d94160                   fld dword ptr [ecx + 0x60]
0051fd90 d86150                   fsub dword ptr [ecx + 0x50]
0051fd93 d9c9                     fxch st(1)
0051fd95 d95dc0                   fstp dword ptr [ebp - 0x40]
0051fd98 d95d8c                   fstp dword ptr [ebp - 0x74]
0051fd9b d94164                   fld dword ptr [ecx + 0x64]
0051fd9e d86154                   fsub dword ptr [ecx + 0x54]
0051fda1 8d4584                   lea eax, [ebp - 0x7c]
0051fda4 d95d90                   fstp dword ptr [ebp - 0x70]
0051fda7 897584                   mov dword ptr [ebp - 0x7c], esi
0051fdaa e881baf0ff               call 0x42b830
0051fdaf d94148                   fld dword ptr [ecx + 0x48]
0051fdb2 d86138                   fsub dword ptr [ecx + 0x38]
0051fdb5 d9e1                     fabs 
0051fdb7 d94158                   fld dword ptr [ecx + 0x58]
0051fdba d86168                   fsub dword ptr [ecx + 0x68]
0051fdbd d9e1                     fabs 
0051fdbf dec1                     faddp st(1)
0051fdc1 d90514175800             fld dword ptr [0x581714]
0051fdc7 d9c9                     fxch st(1)
0051fdc9 d8c9                     fmul st(1)
0051fdcb d9414c                   fld dword ptr [ecx + 0x4c]
0051fdce d8613c                   fsub dword ptr [ecx + 0x3c]
0051fdd1 d9c9                     fxch st(1)
0051fdd3 d95dc8                   fstp dword ptr [ebp - 0x38]
0051fdd6 d9e1                     fabs 
0051fdd8 d9415c                   fld dword ptr [ecx + 0x5c]
0051fddb d8616c                   fsub dword ptr [ecx + 0x6c]
0051fdde d9e1                     fabs 
0051fde0 dec1                     faddp st(1)
0051fde2 dec9                     fmulp st(1)
0051fde4 d9c9                     fxch st(1)
0051fde6 d95db0                   fstp dword ptr [ebp - 0x50]
0051fde9 d95dd0                   fstp dword ptr [ebp - 0x30]
0051fdec d945c8                   fld dword ptr [ebp - 0x38]
0051fdef dcc8                     fmul st(0), st(0)
0051fdf1 d945d0                   fld dword ptr [ebp - 0x30]
0051fdf4 dcc8                     fmul st(0), st(0)
0051fdf6 dec1                     faddp st(1)
0051fdf8 d9fa                     fsqrt 
0051fdfa d945c0                   fld dword ptr [ebp - 0x40]
0051fdfd d845b0                   fadd dword ptr [ebp - 0x50]
0051fe00 d80d14175800             fmul dword ptr [0x581714]
0051fe06 d9c9                     fxch st(1)
0051fe08 d95904                   fstp dword ptr [ecx + 4]
0051fe0b d84904                   fmul dword ptr [ecx + 4]
0051fe0e 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fe11 d95904                   fstp dword ptr [ecx + 4]
0051fe14 8b4024                   mov eax, dword ptr [eax + 0x24]
0051fe17 894178                   mov dword ptr [ecx + 0x78], eax
0051fe1a 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fe1d 894824                   mov dword ptr [eax + 0x24], ecx
0051fe20 e969fbffff               jmp 0x51f98e
0051fe25 83f861                   cmp eax, 0x61
0051fe28 7d2a                     jge 0x51fe54
0051fe2a 83f81d                   cmp eax, 0x1d
0051fe2d 0f8583fbffff             jne 0x51f9b6
0051fe33 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fe36 e845e8f0ff               call 0x42e680
0051fe3b 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fe3e d95830                   fstp dword ptr [eax + 0x30]
0051fe41 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fe44 e837e8f0ff               call 0x42e680
0051fe49 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fe4c d95834                   fstp dword ptr [eax + 0x34]
0051fe4f e93afbffff               jmp 0x51f98e
0051fe54 0f8f88000000             jg 0x51fee2
0051fe5a 8b0dbc735900             mov ecx, dword ptr [0x5973bc]
0051fe60 6bf118                   imul esi, ecx, 0x18
0051fe63 a1c0735900               mov eax, dword ptr [0x5973c0]
0051fe68 31d2                     xor edx, edx
0051fe6a 8d5901                   lea ebx, [ecx + 1]
0051fe6d 01c6                     add esi, eax
0051fe6f 891dbc735900             mov dword ptr [0x5973bc], ebx
0051fe75 89f0                     mov eax, esi
0051fe77 bb18000000               mov ebx, 0x18
0051fe7c e80f480100               call 0x534690
0051fe81 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fe84 e8f7e7f0ff               call 0x42e680
0051fe89 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fe8c d95da4                   fstp dword ptr [ebp - 0x5c]
0051fe8f e8ece7f0ff               call 0x42e680
0051fe94 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fe97 d95da8                   fstp dword ptr [ebp - 0x58]
0051fe9a e8e1e7f0ff               call 0x42e680
0051fe9f 8b45a4                   mov eax, dword ptr [ebp - 0x5c]
0051fea2 8906                     mov dword ptr [esi], eax
0051fea4 8b45a8                   mov eax, dword ptr [ebp - 0x58]
0051fea7 d95da8                   fstp dword ptr [ebp - 0x58]
0051feaa 894604                   mov dword ptr [esi + 4], eax
0051fead 8b45a8                   mov eax, dword ptr [ebp - 0x58]
0051feb0 894608                   mov dword ptr [esi + 8], eax
0051feb3 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051feb6 c7460c00000000           mov dword ptr [esi + 0xc], 0
0051febd e8bee7f0ff               call 0x42e680
0051fec2 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051fec5 d95e10                   fstp dword ptr [esi + 0x10]
0051fec8 8b4028                   mov eax, dword ptr [eax + 0x28]
0051fecb 85c0                     test eax, eax
0051fecd 0f8445010000             je 0x520018
0051fed3 8b7814                   mov edi, dword ptr [eax + 0x14]
0051fed6 85ff                     test edi, edi
0051fed8 0f842b010000             je 0x520009
0051fede 89f8                     mov eax, edi
0051fee0 ebf1                     jmp 0x51fed3
0051fee2 83f873                   cmp eax, 0x73
0051fee5 0f85cbfaffff             jne 0x51f9b6
0051feeb 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051feee 8b55e4                   mov edx, dword ptr [ebp - 0x1c]
0051fef1 e88ae7f0ff               call 0x42e680
0051fef6 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051fef9 d95da8                   fstp dword ptr [ebp - 0x58]
0051fefc e87fe7f0ff               call 0x42e680
0051ff01 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051ff04 d95dcc                   fstp dword ptr [ebp - 0x34]
0051ff07 e874e7f0ff               call 0x42e680
0051ff0c 8b45a8                   mov eax, dword ptr [ebp - 0x58]
0051ff0f c7425800000000           mov dword ptr [edx + 0x58], 0
0051ff16 89424c                   mov dword ptr [edx + 0x4c], eax
0051ff19 8b45cc                   mov eax, dword ptr [ebp - 0x34]
0051ff1c d95dc4                   fstp dword ptr [ebp - 0x3c]
0051ff1f 894250                   mov dword ptr [edx + 0x50], eax
0051ff22 8b45c4                   mov eax, dword ptr [ebp - 0x3c]
0051ff25 8b75a8                   mov esi, dword ptr [ebp - 0x58]
0051ff28 894254                   mov dword ptr [edx + 0x54], eax
0051ff2b f7c6ffffff7f             test esi, 0x7fffffff
0051ff31 0f8557faffff             jne 0x51f98e
0051ff37 f745ccffffff7f           test dword ptr [ebp - 0x34], 0x7fffffff
0051ff3e 0f854afaffff             jne 0x51f98e
0051ff44 f745c4ffffff7f           test dword ptr [ebp - 0x3c], 0x7fffffff
0051ff4b 0f853dfaffff             jne 0x51f98e
0051ff51 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0051ff54 e897070000               call 0x5206f0
0051ff59 e930faffff               jmp 0x51f98e
0051ff5e 7f7d                     jg 0x51ffdd
0051ff60 8b55d4                   mov edx, dword ptr [ebp - 0x2c]
0051ff63 a1b0735900               mov eax, dword ptr [0x5973b0]
0051ff68 31c9                     xor ecx, ecx
0051ff6a 31db                     xor ebx, ebx
0051ff6c e85feff0ff               call 0x42eed0
0051ff71 8b15b0735900             mov edx, dword ptr [0x5973b0]
0051ff77 31db                     xor ebx, ebx
0051ff79 89c1                     mov ecx, eax
0051ff7b e850f0f0ff               call 0x42efd0
0051ff80 bb14000000               mov ebx, 0x14
0051ff85 83c120                   add ecx, 0x20
0051ff88 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0051ff8b 894de4                   mov dword ptr [ebp - 0x1c], ecx
0051ff8e 8d5101                   lea edx, [ecx + 1]
0051ff91 e82ae8f0ff               call 0x42e7c0
0051ff96 8a5170                   mov dl, byte ptr [ecx + 0x70]
0051ff99 c7414400000000           mov dword ptr [ecx + 0x44], 0
0051ffa0 80caff                   or dl, 0xff
0051ffa3 885170                   mov byte ptr [ecx + 0x70], dl
0051ffa6 8b45ac                   mov eax, dword ptr [ebp - 0x54]
0051ffa9 8a7171                   mov dh, byte ptr [ecx + 0x71]
0051ffac c741480000803f           mov dword ptr [ecx + 0x48], 0x3f800000
0051ffb3 80ce0f                   or dh, 0xf
0051ffb6 66c741720000             mov word ptr [ecx + 0x72], 0
0051ffbc 88f3                     mov bl, dh
0051ffbe 887171                   mov byte ptr [ecx + 0x71], dh
0051ffc1 80cbf0                   or bl, 0xf0
0051ffc4 89ca                     mov edx, ecx
0051ffc6 885971                   mov byte ptr [ecx + 0x71], bl
0051ffc9 8b5dd4                   mov ebx, dword ptr [ebp - 0x2c]
0051ffcc 8b4970                   mov ecx, dword ptr [ecx + 0x70]
0051ffcf 43                       inc ebx
0051ffd0 09c1                     or ecx, eax
0051ffd2 895dd4                   mov dword ptr [ebp - 0x2c], ebx
0051ffd5 894a70                   mov dword ptr [edx + 0x70], ecx
0051ffd8 e9b1f9ffff               jmp 0x51f98e
0051ffdd 83f8f5                   cmp eax, -0xb
0051ffe0 0f85d0f9ffff             jne 0x51f9b6
0051ffe6 8b55e8                   mov edx, dword ptr [ebp - 0x18]
0051ffe9 b808000000               mov eax, 8
0051ffee e8dd8ffdff               call 0x4f8fd0
0051fff3 a1b0735900               mov eax, dword ptr [0x5973b0]
0051fff8 31d2                     xor edx, edx
0051fffa e8c1f0f0ff               call 0x42f0c0
0051ffff 8d65ec                   lea esp, [ebp - 0x14]
00520002 5f                       pop edi
00520003 5e                       pop esi
00520004 5a                       pop edx
00520005 59                       pop ecx
00520006 5b                       pop ebx
00520007 5d                       pop ebp
00520008 c3                       ret 
00520009 897014                   mov dword ptr [eax + 0x14], esi
0052000c c7461400000000           mov dword ptr [esi + 0x14], 0
00520013 e976f9ffff               jmp 0x51f98e
00520018 8b45e4                   mov eax, dword ptr [ebp - 0x1c]
0052001b 897028                   mov dword ptr [eax + 0x28], esi
0052001e c7461400000000           mov dword ptr [esi + 0x14], 0
00520025 e964f9ffff               jmp 0x51f98e
