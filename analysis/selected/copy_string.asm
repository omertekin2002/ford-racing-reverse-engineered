; Analyst label: copy_string; export span 0x00401b20..0x00401b45
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00401b20 56                       push esi
00401b21 57                       push edi
00401b22 89de                     mov esi, ebx
00401b24 89c7                     mov edi, eax
00401b26 57                       push edi
00401b27 8a06                     mov al, byte ptr [esi]
00401b29 8807                     mov byte ptr [edi], al
00401b2b 3c00                     cmp al, 0
00401b2d 7410                     je 0x401b3f
00401b2f 8a4601                   mov al, byte ptr [esi + 1]
00401b32 83c602                   add esi, 2
00401b35 884701                   mov byte ptr [edi + 1], al
00401b38 83c702                   add edi, 2
00401b3b 3c00                     cmp al, 0
00401b3d 75e8                     jne 0x401b27
00401b3f 5f                       pop edi
00401b40 89f8                     mov eax, edi
00401b42 5f                       pop edi
00401b43 5e                       pop esi
00401b44 c3                       ret 
