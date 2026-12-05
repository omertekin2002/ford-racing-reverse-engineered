; Analyst label: copy_setup_record; export span 0x00524700..0x00524adc
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00524700 55                       push ebp
00524701 89e5                     mov ebp, esp
00524703 53                       push ebx
00524704 51                       push ecx
00524705 56                       push esi
00524706 57                       push edi
00524707 83ec08                   sub esp, 8
0052470a 8945ec                   mov dword ptr [ebp - 0x14], eax
0052470d d94218                   fld dword ptr [edx + 0x18]
00524710 8b4dec                   mov ecx, dword ptr [ebp - 0x14]
00524713 8d721c                   lea esi, [edx + 0x1c]
00524716 d95818                   fstp dword ptr [eax + 0x18]
00524719 8a4214                   mov al, byte ptr [edx + 0x14]
0052471c 8d791c                   lea edi, [ecx + 0x1c]
0052471f 884114                   mov byte ptr [ecx + 0x14], al
00524722 b928000000               mov ecx, 0x28
00524727 57                       push edi
00524728 89c8                     mov eax, ecx
0052472a c1e902                   shr ecx, 2
0052472d f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052472f 8ac8                     mov cl, al
00524731 80e103                   and cl, 3
00524734 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524736 5f                       pop edi
00524737 8b7dec                   mov edi, dword ptr [ebp - 0x14]
0052473a b90c000000               mov ecx, 0xc
0052473f 8d7244                   lea esi, [edx + 0x44]
00524742 83c744                   add edi, 0x44
00524745 57                       push edi
00524746 89c8                     mov eax, ecx
00524748 c1e902                   shr ecx, 2
0052474b f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052474d 8ac8                     mov cl, al
0052474f 80e103                   and cl, 3
00524752 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524754 5f                       pop edi
00524755 d94250                   fld dword ptr [edx + 0x50]
00524758 8b45ec                   mov eax, dword ptr [ebp - 0x14]
0052475b b90c000000               mov ecx, 0xc
00524760 8d7254                   lea esi, [edx + 0x54]
00524763 8d7854                   lea edi, [eax + 0x54]
00524766 d95850                   fstp dword ptr [eax + 0x50]
00524769 57                       push edi
0052476a 89c8                     mov eax, ecx
0052476c c1e902                   shr ecx, 2
0052476f f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
00524771 8ac8                     mov cl, al
00524773 80e103                   and cl, 3
00524776 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524778 5f                       pop edi
00524779 8b7dec                   mov edi, dword ptr [ebp - 0x14]
0052477c b90c000000               mov ecx, 0xc
00524781 8d7260                   lea esi, [edx + 0x60]
00524784 83c760                   add edi, 0x60
00524787 57                       push edi
00524788 89c8                     mov eax, ecx
0052478a c1e902                   shr ecx, 2
0052478d f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052478f 8ac8                     mov cl, al
00524791 80e103                   and cl, 3
00524794 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524796 5f                       pop edi
00524797 8b7dec                   mov edi, dword ptr [ebp - 0x14]
0052479a b90c000000               mov ecx, 0xc
0052479f 8d726c                   lea esi, [edx + 0x6c]
005247a2 83c76c                   add edi, 0x6c
005247a5 57                       push edi
005247a6 89c8                     mov eax, ecx
005247a8 c1e902                   shr ecx, 2
005247ab f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
005247ad 8ac8                     mov cl, al
005247af 80e103                   and cl, 3
005247b2 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005247b4 5f                       pop edi
005247b5 8b7dec                   mov edi, dword ptr [ebp - 0x14]
005247b8 b90c000000               mov ecx, 0xc
005247bd 8d7278                   lea esi, [edx + 0x78]
005247c0 83c778                   add edi, 0x78
005247c3 57                       push edi
005247c4 89c8                     mov eax, ecx
005247c6 c1e902                   shr ecx, 2
005247c9 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
005247cb 8ac8                     mov cl, al
005247cd 80e103                   and cl, 3
005247d0 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005247d2 5f                       pop edi
005247d3 8b7dec                   mov edi, dword ptr [ebp - 0x14]
005247d6 b90c000000               mov ecx, 0xc
005247db 8db284000000             lea esi, [edx + 0x84]
005247e1 81c784000000             add edi, 0x84
005247e7 57                       push edi
005247e8 89c8                     mov eax, ecx
005247ea c1e902                   shr ecx, 2
005247ed f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
005247ef 8ac8                     mov cl, al
005247f1 80e103                   and cl, 3
005247f4 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005247f6 5f                       pop edi
005247f7 8b7dec                   mov edi, dword ptr [ebp - 0x14]
005247fa b90c000000               mov ecx, 0xc
005247ff 8db290000000             lea esi, [edx + 0x90]
00524805 81c790000000             add edi, 0x90
0052480b 57                       push edi
0052480c 89c8                     mov eax, ecx
0052480e c1e902                   shr ecx, 2
00524811 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
00524813 8ac8                     mov cl, al
00524815 80e103                   and cl, 3
00524818 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
0052481a 5f                       pop edi
0052481b 8b7dec                   mov edi, dword ptr [ebp - 0x14]
0052481e b90c000000               mov ecx, 0xc
00524823 8db29c000000             lea esi, [edx + 0x9c]
00524829 81c79c000000             add edi, 0x9c
0052482f 57                       push edi
00524830 89c8                     mov eax, ecx
00524832 c1e902                   shr ecx, 2
00524835 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
00524837 8ac8                     mov cl, al
00524839 80e103                   and cl, 3
0052483c f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
0052483e 5f                       pop edi
0052483f 8b7dec                   mov edi, dword ptr [ebp - 0x14]
00524842 b90c000000               mov ecx, 0xc
00524847 8db2a8000000             lea esi, [edx + 0xa8]
0052484d 81c7a8000000             add edi, 0xa8
00524853 57                       push edi
00524854 89c8                     mov eax, ecx
00524856 c1e902                   shr ecx, 2
00524859 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052485b 8ac8                     mov cl, al
0052485d 80e103                   and cl, 3
00524860 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524862 5f                       pop edi
00524863 8b7dec                   mov edi, dword ptr [ebp - 0x14]
00524866 b90c000000               mov ecx, 0xc
0052486b 8db2b4000000             lea esi, [edx + 0xb4]
00524871 81c7b4000000             add edi, 0xb4
00524877 57                       push edi
00524878 89c8                     mov eax, ecx
0052487a c1e902                   shr ecx, 2
0052487d f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052487f 8ac8                     mov cl, al
00524881 80e103                   and cl, 3
00524884 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524886 5f                       pop edi
00524887 8b7dec                   mov edi, dword ptr [ebp - 0x14]
0052488a b90c000000               mov ecx, 0xc
0052488f 8db2c0000000             lea esi, [edx + 0xc0]
00524895 81c7c0000000             add edi, 0xc0
0052489b 57                       push edi
0052489c 89c8                     mov eax, ecx
0052489e c1e902                   shr ecx, 2
005248a1 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
005248a3 8ac8                     mov cl, al
005248a5 80e103                   and cl, 3
005248a8 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005248aa 5f                       pop edi
005248ab 8b7dec                   mov edi, dword ptr [ebp - 0x14]
005248ae b90c000000               mov ecx, 0xc
005248b3 8db2cc000000             lea esi, [edx + 0xcc]
005248b9 81c7cc000000             add edi, 0xcc
005248bf 57                       push edi
005248c0 89c8                     mov eax, ecx
005248c2 c1e902                   shr ecx, 2
005248c5 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
005248c7 8ac8                     mov cl, al
005248c9 80e103                   and cl, 3
005248cc f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005248ce 5f                       pop edi
005248cf 8b7dec                   mov edi, dword ptr [ebp - 0x14]
005248d2 b90c000000               mov ecx, 0xc
005248d7 8db2d8000000             lea esi, [edx + 0xd8]
005248dd 81c7d8000000             add edi, 0xd8
005248e3 57                       push edi
005248e4 89c8                     mov eax, ecx
005248e6 c1e902                   shr ecx, 2
005248e9 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
005248eb 8ac8                     mov cl, al
005248ed 80e103                   and cl, 3
005248f0 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005248f2 5f                       pop edi
005248f3 8b7dec                   mov edi, dword ptr [ebp - 0x14]
005248f6 b90c000000               mov ecx, 0xc
005248fb 8db2e4000000             lea esi, [edx + 0xe4]
00524901 81c7e4000000             add edi, 0xe4
00524907 57                       push edi
00524908 89c8                     mov eax, ecx
0052490a c1e902                   shr ecx, 2
0052490d f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052490f 8ac8                     mov cl, al
00524911 80e103                   and cl, 3
00524914 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524916 5f                       pop edi
00524917 8b7dec                   mov edi, dword ptr [ebp - 0x14]
0052491a b90c000000               mov ecx, 0xc
0052491f 8db2f0000000             lea esi, [edx + 0xf0]
00524925 81c7f0000000             add edi, 0xf0
0052492b 57                       push edi
0052492c 89c8                     mov eax, ecx
0052492e c1e902                   shr ecx, 2
00524931 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
00524933 8ac8                     mov cl, al
00524935 80e103                   and cl, 3
00524938 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
0052493a 5f                       pop edi
0052493b 8b7dec                   mov edi, dword ptr [ebp - 0x14]
0052493e b90c000000               mov ecx, 0xc
00524943 8db208010000             lea esi, [edx + 0x108]
00524949 81c708010000             add edi, 0x108
0052494f 57                       push edi
00524950 89c8                     mov eax, ecx
00524952 c1e902                   shr ecx, 2
00524955 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
00524957 8ac8                     mov cl, al
00524959 80e103                   and cl, 3
0052495c f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
0052495e 5f                       pop edi
0052495f 8b7dec                   mov edi, dword ptr [ebp - 0x14]
00524962 b90c000000               mov ecx, 0xc
00524967 8db2fc000000             lea esi, [edx + 0xfc]
0052496d 81c7fc000000             add edi, 0xfc
00524973 57                       push edi
00524974 89c8                     mov eax, ecx
00524976 c1e902                   shr ecx, 2
00524979 f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052497b 8ac8                     mov cl, al
0052497d 80e103                   and cl, 3
00524980 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
00524982 5f                       pop edi
00524983 8b7dec                   mov edi, dword ptr [ebp - 0x14]
00524986 b91c000000               mov ecx, 0x1c
0052498b 8db214010000             lea esi, [edx + 0x114]
00524991 81c714010000             add edi, 0x114
00524997 57                       push edi
00524998 89c8                     mov eax, ecx
0052499a c1e902                   shr ecx, 2
0052499d f2a5                     movsd dword ptr es:[edi], dword ptr [esi]
0052499f 8ac8                     mov cl, al
005249a1 80e103                   and cl, 3
005249a4 f2a4                     repne movsb byte ptr es:[edi], byte ptr [esi]
005249a6 5f                       pop edi
005249a7 8b45ec                   mov eax, dword ptr [ebp - 0x14]
005249aa e801b9ffff               call 0x5202b0
005249af 89c6                     mov esi, eax
005249b1 89c1                     mov ecx, eax
005249b3 85c0                     test eax, eax
005249b5 0f84f6000000             je 0x524ab1
005249bb 8d5de8                   lea ebx, [ebp - 0x18]
005249be ba01000000               mov edx, 1
005249c3 e808f9feff               call 0x5142d0
005249c8 d945e8                   fld dword ptr [ebp - 0x18]
005249cb d80dc8215800             fmul dword ptr [0x5821c8]
005249d1 8b45ec                   mov eax, dword ptr [ebp - 0x14]
005249d4 d955e8                   fst dword ptr [ebp - 0x18]
005249d7 d86058                   fsub dword ptr [eax + 0x58]
005249da d9e1                     fabs 
005249dc d9e8                     fld1 
005249de ded9                     fcompp 
005249e0 dfe0                     fnstsw ax
005249e2 9e                       sahf 
005249e3 7311                     jae 0x5249f6
005249e5 8d4601                   lea eax, [esi + 1]
005249e8 50                       push eax
005249e9 68bc205800               push 0x5820bc
005249ee e80d4cfdff               call 0x4f9600
005249f3 83c408                   add esp, 8
005249f6 8b45ec                   mov eax, dword ptr [ebp - 0x14]
005249f9 d94058                   fld dword ptr [eax + 0x58]
005249fc d80dcc215800             fmul dword ptr [0x5821cc]
00524a02 83ec04                   sub esp, 4
00524a05 ba01000000               mov edx, 1
00524a0a 89c8                     mov eax, ecx
00524a0c d91c24                   fstp dword ptr [esp]
00524a0f e82cf7feff               call 0x514140
00524a14 85c0                     test eax, eax
00524a16 7514                     jne 0x524a2c
00524a18 8b1d5c315900             mov ebx, dword ptr [0x59315c]
00524a1e 53                       push ebx
00524a1f 6804215800               push 0x582104
00524a24 e8d74bfdff               call 0x4f9600
00524a29 83c408                   add esp, 8
00524a2c 8d5de8                   lea ebx, [ebp - 0x18]
00524a2f ba08000000               mov edx, 8
00524a34 89c8                     mov eax, ecx
00524a36 e895f8feff               call 0x5142d0
00524a3b d945e8                   fld dword ptr [ebp - 0x18]
00524a3e d80dc8215800             fmul dword ptr [0x5821c8]
00524a44 8b45ec                   mov eax, dword ptr [ebp - 0x14]
00524a47 d955e8                   fst dword ptr [ebp - 0x18]
00524a4a d8605c                   fsub dword ptr [eax + 0x5c]
00524a4d d9e1                     fabs 
00524a4f d9e8                     fld1 
00524a51 ded9                     fcompp 
00524a53 dfe0                     fnstsw ax
00524a55 9e                       sahf 
00524a56 7311                     jae 0x524a69
00524a58 8d4101                   lea eax, [ecx + 1]
00524a5b 50                       push eax
00524a5c 6828215800               push 0x582128
00524a61 e89a4bfdff               call 0x4f9600
00524a66 83c408                   add esp, 8
00524a69 8b45ec                   mov eax, dword ptr [ebp - 0x14]
00524a6c d9405c                   fld dword ptr [eax + 0x5c]
00524a6f d80dcc215800             fmul dword ptr [0x5821cc]
00524a75 83ec04                   sub esp, 4
00524a78 ba08000000               mov edx, 8
00524a7d 89c8                     mov eax, ecx
00524a7f d91c24                   fstp dword ptr [esp]
00524a82 e8b9f6feff               call 0x514140
00524a87 85c0                     test eax, eax
00524a89 7409                     je 0x524a94
00524a8b 8d65f0                   lea esp, [ebp - 0x10]
00524a8e 5f                       pop edi
00524a8f 5e                       pop esi
00524a90 59                       pop ecx
00524a91 5b                       pop ebx
00524a92 5d                       pop ebp
00524a93 c3                       ret 
00524a94 8b3578315900             mov esi, dword ptr [0x593178]
00524a9a 56                       push esi
00524a9b 6804215800               push 0x582104
00524aa0 e85b4bfdff               call 0x4f9600
00524aa5 83c408                   add esp, 8
00524aa8 8d65f0                   lea esp, [ebp - 0x10]
00524aab 5f                       pop edi
00524aac 5e                       pop esi
00524aad 59                       pop ecx
00524aae 5b                       pop ebx
00524aaf 5d                       pop ebp
00524ab0 c3                       ret 
00524ab1 bafd020000               mov edx, 0x2fd
00524ab6 b864205800               mov eax, 0x582064
00524abb 31db                     xor ebx, ebx
00524abd e8be5aeeff               call 0x40a580
00524ac2 8b55ec                   mov edx, dword ptr [ebp - 0x14]
00524ac5 52                       push edx
00524ac6 689c215800               push 0x58219c
00524acb e8705beeff               call 0x40a640
00524ad0 83c408                   add esp, 8
00524ad3 8d65f0                   lea esp, [ebp - 0x10]
00524ad6 5f                       pop edi
00524ad7 5e                       pop esi
00524ad8 59                       pop ecx
00524ad9 5b                       pop ebx
00524ada 5d                       pop ebp
00524adb c3                       ret 
