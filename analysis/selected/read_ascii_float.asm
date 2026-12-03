; Analyst label: read_ascii_float; export span 0x0042d430..0x0042d5b8
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042d430 55                       push ebp
0042d431 89e5                     mov ebp, esp
0042d433 53                       push ebx
0042d434 51                       push ecx
0042d435 52                       push edx
0042d436 56                       push esi
0042d437 57                       push edi
0042d438 83ec1c                   sub esp, 0x1c
0042d43b 89c1                     mov ecx, eax
0042d43d e87efbffff               call 0x42cfc0
0042d442 bf01000000               mov edi, 1
0042d447 ba02000000               mov edx, 2
0042d44c 8d45e0                   lea eax, [ebp - 0x20]
0042d44f 8b5904                   mov ebx, dword ptr [ecx + 4]
0042d452 be02000000               mov esi, 2
0042d457 e85445fdff               call 0x4019b0
0042d45c 31c0                     xor eax, eax
0042d45e 8a45e0                   mov al, byte ptr [ebp - 0x20]
0042d461 f6806d7a590020           test byte ptr [eax + 0x597a6d], 0x20
0042d468 750e                     jne 0x42d478
0042d46a 3c2d                     cmp al, 0x2d
0042d46c 740a                     je 0x42d478
0042d46e 8d45e0                   lea eax, [ebp - 0x20]
0042d471 89f2                     mov edx, esi
0042d473 8b5904                   mov ebx, dword ptr [ecx + 4]
0042d476 ebdf                     jmp 0x42d457
0042d478 807de02d                 cmp byte ptr [ebp - 0x20], 0x2d
0042d47c 7448                     je 0x42d4c6
0042d47e 31d2                     xor edx, edx
0042d480 be02000000               mov esi, 2
0042d485 8955d8                   mov dword ptr [ebp - 0x28], edx
0042d488 8955dc                   mov dword ptr [ebp - 0x24], edx
0042d48b 31c0                     xor eax, eax
0042d48d 8a45e0                   mov al, byte ptr [ebp - 0x20]
0042d490 e8abfbffff               call 0x42d040
0042d495 85c0                     test eax, eax
0042d497 7544                     jne 0x42d4dd
0042d499 dd45d8                   fld qword ptr [ebp - 0x28]
0042d49c dc0d64b85400             fmul qword ptr [0x54b864]
0042d4a2 8a45e0                   mov al, byte ptr [ebp - 0x20]
0042d4a5 89f2                     mov edx, esi
0042d4a7 83e830                   sub eax, 0x30
0042d4aa 8b5904                   mov ebx, dword ptr [ecx + 4]
0042d4ad 8945e8                   mov dword ptr [ebp - 0x18], eax
0042d4b0 dd5dd8                   fstp qword ptr [ebp - 0x28]
0042d4b3 db45e8                   fild dword ptr [ebp - 0x18]
0042d4b6 dc45d8                   fadd qword ptr [ebp - 0x28]
0042d4b9 8d45e0                   lea eax, [ebp - 0x20]
0042d4bc dd5dd8                   fstp qword ptr [ebp - 0x28]
0042d4bf e8ec44fdff               call 0x4019b0
0042d4c4 ebc5                     jmp 0x42d48b
0042d4c6 ba02000000               mov edx, 2
0042d4cb 8d45e0                   lea eax, [ebp - 0x20]
0042d4ce 8b5904                   mov ebx, dword ptr [ecx + 4]
0042d4d1 bfffffffff               mov edi, 0xffffffff
0042d4d6 e8d544fdff               call 0x4019b0
0042d4db eba1                     jmp 0x42d47e
0042d4dd 807de02e                 cmp byte ptr [ebp - 0x20], 0x2e
0042d4e1 0f85ba000000             jne 0x42d5a1
0042d4e7 ba02000000               mov edx, 2
0042d4ec 8d45e0                   lea eax, [ebp - 0x20]
0042d4ef 8b5904                   mov ebx, dword ptr [ecx + 4]
0042d4f2 be01000000               mov esi, 1
0042d4f7 e8b444fdff               call 0x4019b0
0042d4fc 85c0                     test eax, eax
0042d4fe 7465                     je 0x42d565
0042d500 31c0                     xor eax, eax
0042d502 8a45e0                   mov al, byte ptr [ebp - 0x20]
0042d505 e836fbffff               call 0x42d040
0042d50a 85c0                     test eax, eax
0042d50c 0f858f000000             jne 0x42d5a1
0042d512 6bf60a                   imul esi, esi, 0xa
0042d515 8a45e0                   mov al, byte ptr [ebp - 0x20]
0042d518 83e830                   sub eax, 0x30
0042d51b 8945e8                   mov dword ptr [ebp - 0x18], eax
0042d51e d9ee                     fldz 
0042d520 db45e8                   fild dword ptr [ebp - 0x18]
0042d523 dd5dd0                   fstp qword ptr [ebp - 0x30]
0042d526 dc5dd0                   fcomp qword ptr [ebp - 0x30]
0042d529 dfe0                     fnstsw ax
0042d52b 9e                       sahf 
0042d52c 775a                     ja 0x42d588
0042d52e dd45d0                   fld qword ptr [ebp - 0x30]
0042d531 dc1d6cb85400             fcomp qword ptr [0x54b86c]
0042d537 dfe0                     fnstsw ax
0042d539 9e                       sahf 
0042d53a 774c                     ja 0x42d588
0042d53c 8975e8                   mov dword ptr [ebp - 0x18], esi
0042d53f db45e8                   fild dword ptr [ebp - 0x18]
0042d542 dc7dd0                   fdivr qword ptr [ebp - 0x30]
0042d545 dd45d8                   fld qword ptr [ebp - 0x28]
0042d548 ba02000000               mov edx, 2
0042d54d 8d45e0                   lea eax, [ebp - 0x20]
0042d550 d9c9                     fxch st(1)
0042d552 dd5dd0                   fstp qword ptr [ebp - 0x30]
0042d555 dc45d0                   fadd qword ptr [ebp - 0x30]
0042d558 8b5904                   mov ebx, dword ptr [ecx + 4]
0042d55b dd5dd8                   fstp qword ptr [ebp - 0x28]
0042d55e e84d44fdff               call 0x4019b0
0042d563 eb9b                     jmp 0x42d500
0042d565 bace010000               mov edx, 0x1ce
0042d56a b8dcb75400               mov eax, 0x54b7dc
0042d56f 31db                     xor ebx, ebx
0042d571 e80ad0fdff               call 0x40a580
0042d576 6834b85400               push 0x54b834
0042d57b e8c0d0fdff               call 0x40a640
0042d580 83c404                   add esp, 4
0042d583 e978ffffff               jmp 0x42d500
0042d588 897de8                   mov dword ptr [ebp - 0x18], edi
0042d58b db45e8                   fild dword ptr [ebp - 0x18]
0042d58e dc4dd8                   fmul qword ptr [ebp - 0x28]
0042d591 d95de4                   fstp dword ptr [ebp - 0x1c]
0042d594 d945e4                   fld dword ptr [ebp - 0x1c]
0042d597 8d65ec                   lea esp, [ebp - 0x14]
0042d59a 5f                       pop edi
0042d59b 5e                       pop esi
0042d59c 5a                       pop edx
0042d59d 59                       pop ecx
0042d59e 5b                       pop ebx
0042d59f 5d                       pop ebp
0042d5a0 c3                       ret 
0042d5a1 bb01000000               mov ebx, 1
0042d5a6 baffffffff               mov edx, 0xffffffff
0042d5ab 8b4104                   mov eax, dword ptr [ecx + 4]
0042d5ae 897de8                   mov dword ptr [ebp - 0x18], edi
0042d5b1 e88a43fdff               call 0x401940
0042d5b6 ebd3                     jmp 0x42d58b
