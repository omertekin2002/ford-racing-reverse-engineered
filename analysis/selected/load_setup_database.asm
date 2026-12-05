; Analyst label: load_setup_database; export span 0x00524130..0x005246d5
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00524130 55                       push ebp
00524131 89e5                     mov ebp, esp
00524133 53                       push ebx
00524134 51                       push ecx
00524135 52                       push edx
00524136 56                       push esi
00524137 57                       push edi
00524138 83ec2c                   sub esp, 0x2c
0052413b 6a00                     push 0
0052413d 6a00                     push 0
0052413f bbf0465200               mov ebx, 0x5246f0
00524144 ba30010000               mov edx, 0x130
00524149 6a00                     push 0
0052414b b844205800               mov eax, 0x582044
00524150 31c9                     xor ecx, ecx
00524152 e8f9abf0ff               call 0x42ed50
00524157 686b010000               push 0x16b
0052415c b9944d5900               mov ecx, 0x594d94
00524161 a34c785900               mov dword ptr [0x59784c], eax
00524166 31d2                     xor edx, edx
00524168 31db                     xor ebx, ebx
0052416a b812000000               mov eax, 0x12
0052416f 8955e4                   mov dword ptr [ebp - 0x1c], edx
00524172 8955e8                   mov dword ptr [ebp - 0x18], edx
00524175 ba54205800               mov edx, 0x582054
0052417a 31ff                     xor edi, edi
0052417c e82f4efdff               call 0x4f8fb0
00524181 8b5804                   mov ebx, dword ptr [eax + 4]
00524184 89c6                     mov esi, eax
00524186 85db                     test ebx, ebx
00524188 0f84e0040000             je 0x52466e
0052418e ba02000000               mov edx, 2
00524193 89f0                     mov eax, esi
00524195 e896a3f0ff               call 0x42e530
0052419a 89c1                     mov ecx, eax
0052419c 3dd6000000               cmp eax, 0xd6
005241a1 7d3c                     jge 0x5241df
005241a3 83f818                   cmp eax, 0x18
005241a6 0f8db1010000             jge 0x52435d
005241ac 83f80c                   cmp eax, 0xc
005241af 0f8d41030000             jge 0x5244f6
005241b5 83f8f5                   cmp eax, -0xb
005241b8 0f8d8c030000             jge 0x52454a
005241be ba89020000               mov edx, 0x289
005241c3 b864205800               mov eax, 0x582064
005241c8 31db                     xor ebx, ebx
005241ca e8b163eeff               call 0x40a580
005241cf 51                       push ecx
005241d0 6870215800               push 0x582170
005241d5 e86664eeff               call 0x40a640
005241da 83c408                   add esp, 8
005241dd ebaf                     jmp 0x52418e
005241df 7f0c                     jg 0x5241ed
005241e1 89f0                     mov eax, esi
005241e3 e898a4f0ff               call 0x42e680
005241e8 d95f18                   fstp dword ptr [edi + 0x18]
005241eb eba1                     jmp 0x52418e
005241ed 3d0a010000               cmp eax, 0x10a
005241f2 7d37                     jge 0x52422b
005241f4 3d07010000               cmp eax, 0x107
005241f9 0f8d13010000             jge 0x524312
005241ff 3d05010000               cmp eax, 0x105
00524204 7cb8                     jl 0x5241be
00524206 0f8f8b040000             jg 0x524697
0052420c 89f0                     mov eax, esi
0052420e e86da4f0ff               call 0x42e680
00524213 89f0                     mov eax, esi
00524215 d99f94000000             fstp dword ptr [edi + 0x94]
0052421b e860a4f0ff               call 0x42e680
00524220 d99f98000000             fstp dword ptr [edi + 0x98]
00524226 e963ffffff               jmp 0x52418e
0052422b 7f1f                     jg 0x52424c
0052422d 89f0                     mov eax, esi
0052422f e84ca4f0ff               call 0x42e680
00524234 89f0                     mov eax, esi
00524236 d99f88000000             fstp dword ptr [edi + 0x88]
0052423c e83fa4f0ff               call 0x42e680
00524241 d99f8c000000             fstp dword ptr [edi + 0x8c]
00524247 e942ffffff               jmp 0x52418e
0052424c 3d0d010000               cmp eax, 0x10d
00524251 7d48                     jge 0x52429b
00524253 3d0b010000               cmp eax, 0x10b
00524258 0f8f58040000             jg 0x5246b6
0052425e 89f0                     mov eax, esi
00524260 e81ba4f0ff               call 0x42e680
00524265 89f0                     mov eax, esi
00524267 d99fa0000000             fstp dword ptr [edi + 0xa0]
0052426d e80ea4f0ff               call 0x42e680
00524272 d987a0000000             fld dword ptr [edi + 0xa0]
00524278 d9e8                     fld1 
0052427a def1                     fdivrp st(1)
0052427c d9c9                     fxch st(1)
0052427e d997a4000000             fst dword ptr [edi + 0xa4]
00524284 d9e8                     fld1 
00524286 def1                     fdivrp st(1)
00524288 d9c9                     fxch st(1)
0052428a d99fac000000             fstp dword ptr [edi + 0xac]
00524290 d99fb0000000             fstp dword ptr [edi + 0xb0]
00524296 e9f3feffff               jmp 0x52418e
0052429b 7f1f                     jg 0x5242bc
0052429d 89f0                     mov eax, esi
0052429f e8dca3f0ff               call 0x42e680
005242a4 89f0                     mov eax, esi
005242a6 d99fd0000000             fstp dword ptr [edi + 0xd0]
005242ac e8cfa3f0ff               call 0x42e680
005242b1 d99fd4000000             fstp dword ptr [edi + 0xd4]
005242b7 e9d2feffff               jmp 0x52418e
005242bc 3d68010000               cmp eax, 0x168
005242c1 0f8cf7feffff             jl 0x5241be
005242c7 7f1f                     jg 0x5242e8
005242c9 89f0                     mov eax, esi
005242cb e8b0a3f0ff               call 0x42e680
005242d0 89f0                     mov eax, esi
005242d2 d99f00010000             fstp dword ptr [edi + 0x100]
005242d8 e8a3a3f0ff               call 0x42e680
005242dd d99f04010000             fstp dword ptr [edi + 0x104]
005242e3 e9a6feffff               jmp 0x52418e
005242e8 3d69010000               cmp eax, 0x169
005242ed 0f85cbfeffff             jne 0x5241be
005242f3 89f0                     mov eax, esi
005242f5 e886a3f0ff               call 0x42e680
005242fa 89f0                     mov eax, esi
005242fc d99f0c010000             fstp dword ptr [edi + 0x10c]
00524302 e879a3f0ff               call 0x42e680
00524307 d99f10010000             fstp dword ptr [edi + 0x110]
0052430d e97cfeffff               jmp 0x52418e
00524312 7f1f                     jg 0x524333
00524314 89f0                     mov eax, esi
00524316 e865a3f0ff               call 0x42e680
0052431b 89f0                     mov eax, esi
0052431d d99fdc000000             fstp dword ptr [edi + 0xdc]
00524323 e858a3f0ff               call 0x42e680
00524328 d99fe0000000             fstp dword ptr [edi + 0xe0]
0052432e e95bfeffff               jmp 0x52418e
00524333 3d08010000               cmp eax, 0x108
00524338 0f8f3a030000             jg 0x524678
0052433e 89f0                     mov eax, esi
00524340 e83ba3f0ff               call 0x42e680
00524345 89f0                     mov eax, esi
00524347 d99fc4000000             fstp dword ptr [edi + 0xc4]
0052434d e82ea3f0ff               call 0x42e680
00524352 d99fc8000000             fstp dword ptr [edi + 0xc8]
00524358 e931feffff               jmp 0x52418e
0052435d 7f19                     jg 0x524378
0052435f 89f0                     mov eax, esi
00524361 e81aa3f0ff               call 0x42e680
00524366 89f0                     mov eax, esi
00524368 d95f48                   fstp dword ptr [edi + 0x48]
0052436b e810a3f0ff               call 0x42e680
00524370 d95f4c                   fstp dword ptr [edi + 0x4c]
00524373 e916feffff               jmp 0x52418e
00524378 3d8e000000               cmp eax, 0x8e
0052437d 7d28                     jge 0x5243a7
0052437f 83f845                   cmp eax, 0x45
00524382 0f8c36feffff             jl 0x5241be
00524388 0f8ff0000000             jg 0x52447e
0052438e 89f0                     mov eax, esi
00524390 e8eba2f0ff               call 0x42e680
00524395 89f0                     mov eax, esi
00524397 d95f64                   fstp dword ptr [edi + 0x64]
0052439a e8e1a2f0ff               call 0x42e680
0052439f d95f68                   fstp dword ptr [edi + 0x68]
005243a2 e9e7fdffff               jmp 0x52418e
005243a7 7f2c                     jg 0x5243d5
005243a9 89f0                     mov eax, esi
005243ab e860a2f0ff               call 0x42e610
005243b0 89c2                     mov edx, eax
005243b2 885714                   mov byte ptr [edi + 0x14], dl
005243b5 85c0                     test eax, eax
005243b7 0f84d1fdffff             je 0x52418e
005243bd 89f0                     mov eax, esi
005243bf e84ca2f0ff               call 0x42e610
005243c4 8d4801                   lea ecx, [eax + 1]
005243c7 89f0                     mov eax, esi
005243c9 e8b2a2f0ff               call 0x42e680
005243ce d95c8f1c                 fstp dword ptr [edi + ecx*4 + 0x1c]
005243d2 4a                       dec edx
005243d3 ebe2                     jmp 0x5243b7
005243d5 3d9c000000               cmp eax, 0x9c
005243da 0f8cdefdffff             jl 0x5241be
005243e0 7f25                     jg 0x524407
005243e2 bb14000000               mov ebx, 0x14
005243e7 8d55c0                   lea edx, [ebp - 0x40]
005243ea 89f0                     mov eax, esi
005243ec e8cfa3f0ff               call 0x42e7c0
005243f1 8d45c0                   lea eax, [ebp - 0x40]
005243f4 e8e7060000               call 0x524ae0
005243f9 89c2                     mov edx, eax
005243fb 89f8                     mov eax, edi
005243fd e8fe020000               call 0x524700
00524402 e987fdffff               jmp 0x52418e
00524407 3da8000000               cmp eax, 0xa8
0052440c 0f85acfdffff             jne 0x5241be
00524412 bb08000000               mov ebx, 8
00524417 ba38315900               mov edx, 0x593138
0052441c 89f0                     mov eax, esi
0052441e e8fda3f0ff               call 0x42e820
00524423 898714010000             mov dword ptr [edi + 0x114], eax
00524429 89f0                     mov eax, esi
0052442b e850a2f0ff               call 0x42e680
00524430 89f0                     mov eax, esi
00524432 d99f28010000             fstp dword ptr [edi + 0x128]
00524438 e843a2f0ff               call 0x42e680
0052443d 89f0                     mov eax, esi
0052443f d95ddc                   fstp dword ptr [ebp - 0x24]
00524442 e839a2f0ff               call 0x42e680
00524447 89f0                     mov eax, esi
00524449 d95de0                   fstp dword ptr [ebp - 0x20]
0052444c e82fa2f0ff               call 0x42e680
00524451 8b45dc                   mov eax, dword ptr [ebp - 0x24]
00524454 c7872401000000000000     mov dword ptr [edi + 0x124], 0
0052445e 898718010000             mov dword ptr [edi + 0x118], eax
00524464 8b45e0                   mov eax, dword ptr [ebp - 0x20]
00524467 d95dd4                   fstp dword ptr [ebp - 0x2c]
0052446a 89871c010000             mov dword ptr [edi + 0x11c], eax
00524470 8b45d4                   mov eax, dword ptr [ebp - 0x2c]
00524473 898720010000             mov dword ptr [edi + 0x120], eax
00524479 e910fdffff               jmp 0x52418e
0052447e 83f84d                   cmp eax, 0x4d
00524481 0f8537fdffff             jne 0x5241be
00524487 8b55e4                   mov edx, dword ptr [ebp - 0x1c]
0052448a 31c1                     xor ecx, eax
0052448c 31db                     xor ebx, ebx
0052448e a14c785900               mov eax, dword ptr [0x59784c]
00524493 e838aaf0ff               call 0x42eed0
00524498 8b154c785900             mov edx, dword ptr [0x59784c]
0052449e 31db                     xor ebx, ebx
005244a0 89c7                     mov edi, eax
005244a2 e829abf0ff               call 0x42efd0
005244a7 bb14000000               mov ebx, 0x14
005244ac 83c720                   add edi, 0x20
005244af 89f0                     mov eax, esi
005244b1 89fa                     mov edx, edi
005244b3 e808a3f0ff               call 0x42e7c0
005244b8 89f8                     mov eax, edi
005244ba 8b55e4                   mov edx, dword ptr [ebp - 0x1c]
005244bd e8eebdffff               call 0x5202b0
005244c2 42                       inc edx
005244c3 8945e8                   mov dword ptr [ebp - 0x18], eax
005244c6 8955e4                   mov dword ptr [ebp - 0x1c], edx
005244c9 85c0                     test eax, eax
005244cb 0f85bdfcffff             jne 0x52418e
005244d1 ba1c010000               mov edx, 0x11c
005244d6 b864205800               mov eax, 0x582064
005244db 31db                     xor ebx, ebx
005244dd e89e60eeff               call 0x40a580
005244e2 57                       push edi
005244e3 ba8c205800               mov edx, 0x58208c
005244e8 52                       push edx
005244e9 e85261eeff               call 0x40a640
005244ee 83c408                   add esp, 8
005244f1 e998fcffff               jmp 0x52418e
005244f6 7f1c                     jg 0x524514
005244f8 89f0                     mov eax, esi
005244fa e881a1f0ff               call 0x42e680
005244ff 89f0                     mov eax, esi
00524501 d95f7c                   fstp dword ptr [edi + 0x7c]
00524504 e877a1f0ff               call 0x42e680
00524509 d99f80000000             fstp dword ptr [edi + 0x80]
0052450f e97afcffff               jmp 0x52418e
00524514 83f80d                   cmp eax, 0xd
00524517 7f19                     jg 0x524532
00524519 89f0                     mov eax, esi
0052451b e860a1f0ff               call 0x42e680
00524520 89f0                     mov eax, esi
00524522 d95f70                   fstp dword ptr [edi + 0x70]
00524525 e856a1f0ff               call 0x42e680
0052452a d95f74                   fstp dword ptr [edi + 0x74]
0052452d e95cfcffff               jmp 0x52418e
00524532 83f816                   cmp eax, 0x16
00524535 0f8583fcffff             jne 0x5241be
0052453b 89f0                     mov eax, esi
0052453d e83ea1f0ff               call 0x42e680
00524542 d95f50                   fstp dword ptr [edi + 0x50]
00524545 e944fcffff               jmp 0x52418e
0052454a 0f8e06010000             jle 0x524656
00524550 83f804                   cmp eax, 4
00524553 0f8565fcffff             jne 0x5241be
00524559 8d5dd8                   lea ebx, [ebp - 0x28]
0052455c 89f0                     mov eax, esi
0052455e ba01000000               mov edx, 1
00524563 e818a1f0ff               call 0x42e680
00524568 89f0                     mov eax, esi
0052456a d95f58                   fstp dword ptr [edi + 0x58]
0052456d e80ea1f0ff               call 0x42e680
00524572 8b45e8                   mov eax, dword ptr [ebp - 0x18]
00524575 d95f5c                   fstp dword ptr [edi + 0x5c]
00524578 e853fdfeff               call 0x5142d0
0052457d d945d8                   fld dword ptr [ebp - 0x28]
00524580 d80d94215800             fmul dword ptr [0x582194]
00524586 d955d8                   fst dword ptr [ebp - 0x28]
00524589 d86758                   fsub dword ptr [edi + 0x58]
0052458c d9e1                     fabs 
0052458e d9e8                     fld1 
00524590 ded9                     fcompp 
00524592 dfe0                     fnstsw ax
00524594 9e                       sahf 
00524595 7313                     jae 0x5245aa
00524597 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0052459a 40                       inc eax
0052459b 50                       push eax
0052459c babc205800               mov edx, 0x5820bc
005245a1 52                       push edx
005245a2 e85950fdff               call 0x4f9600
005245a7 83c408                   add esp, 8
005245aa d94758                   fld dword ptr [edi + 0x58]
005245ad d80d98215800             fmul dword ptr [0x582198]
005245b3 83ec04                   sub esp, 4
005245b6 ba01000000               mov edx, 1
005245bb 8b45e8                   mov eax, dword ptr [ebp - 0x18]
005245be d91c24                   fstp dword ptr [esp]
005245c1 e87afbfeff               call 0x514140
005245c6 85c0                     test eax, eax
005245c8 7514                     jne 0x5245de
005245ca 8b1d5c315900             mov ebx, dword ptr [0x59315c]
005245d0 53                       push ebx
005245d1 6804215800               push 0x582104
005245d6 e82550fdff               call 0x4f9600
005245db 83c408                   add esp, 8
005245de 8d5dd8                   lea ebx, [ebp - 0x28]
005245e1 ba08000000               mov edx, 8
005245e6 8b45e8                   mov eax, dword ptr [ebp - 0x18]
005245e9 e8e2fcfeff               call 0x5142d0
005245ee d945d8                   fld dword ptr [ebp - 0x28]
005245f1 d80d94215800             fmul dword ptr [0x582194]
005245f7 d955d8                   fst dword ptr [ebp - 0x28]
005245fa d8675c                   fsub dword ptr [edi + 0x5c]
005245fd d9e1                     fabs 
005245ff d9e8                     fld1 
00524601 ded9                     fcompp 
00524603 dfe0                     fnstsw ax
00524605 9e                       sahf 
00524606 7312                     jae 0x52461a
00524608 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0052460b 40                       inc eax
0052460c 50                       push eax
0052460d 6828215800               push 0x582128
00524612 e8e94ffdff               call 0x4f9600
00524617 83c408                   add esp, 8
0052461a d9475c                   fld dword ptr [edi + 0x5c]
0052461d d80d98215800             fmul dword ptr [0x582198]
00524623 83ec04                   sub esp, 4
00524626 ba08000000               mov edx, 8
0052462b 8b45e8                   mov eax, dword ptr [ebp - 0x18]
0052462e d91c24                   fstp dword ptr [esp]
00524631 e80afbfeff               call 0x514140
00524636 85c0                     test eax, eax
00524638 0f8550fbffff             jne 0x52418e
0052463e a178315900               mov eax, dword ptr [0x593178]
00524643 50                       push eax
00524644 6804215800               push 0x582104
00524649 e8b24ffdff               call 0x4f9600
0052464e 83c408                   add esp, 8
00524651 e938fbffff               jmp 0x52418e
00524656 b812000000               mov eax, 0x12
0052465b 89f2                     mov edx, esi
0052465d e86e49fdff               call 0x4f8fd0
00524662 a14c785900               mov eax, dword ptr [0x59784c]
00524667 31d2                     xor edx, edx
00524669 e852aaf0ff               call 0x42f0c0
0052466e 8d65ec                   lea esp, [ebp - 0x14]
00524671 5f                       pop edi
00524672 5e                       pop esi
00524673 5a                       pop edx
00524674 59                       pop ecx
00524675 5b                       pop ebx
00524676 5d                       pop ebp
00524677 c3                       ret 
00524678 89f0                     mov eax, esi
0052467a e801a0f0ff               call 0x42e680
0052467f 89f0                     mov eax, esi
00524681 d99fb8000000             fstp dword ptr [edi + 0xb8]
00524687 e8f49ff0ff               call 0x42e680
0052468c d99fbc000000             fstp dword ptr [edi + 0xbc]
00524692 e9f7faffff               jmp 0x52418e
00524697 89f0                     mov eax, esi
00524699 e8e29ff0ff               call 0x42e680
0052469e 89f0                     mov eax, esi
005246a0 d99fe8000000             fstp dword ptr [edi + 0xe8]
005246a6 e8d59ff0ff               call 0x42e680
005246ab d99fec000000             fstp dword ptr [edi + 0xec]
005246b1 e9d8faffff               jmp 0x52418e
005246b6 89f0                     mov eax, esi
005246b8 e8c39ff0ff               call 0x42e680
005246bd 89f0                     mov eax, esi
005246bf d99ff4000000             fstp dword ptr [edi + 0xf4]
005246c5 e8b69ff0ff               call 0x42e680
005246ca d99ff8000000             fstp dword ptr [edi + 0xf8]
005246d0 e9b9faffff               jmp 0x52418e
