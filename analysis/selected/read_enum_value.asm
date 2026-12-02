; Analyst label: read_enum_value; export span 0x0042e820..0x0042e87a
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042e820 51                       push ecx
0042e821 56                       push esi
0042e822 89c1                     mov ecx, eax
0042e824 8b00                     mov eax, dword ptr [eax]
0042e826 31f6                     xor esi, esi
0042e828 83f801                   cmp eax, 1
0042e82b 7312                     jae 0x42e83f
0042e82d 85c0                     test eax, eax
0042e82f 7515                     jne 0x42e846
0042e831 89c8                     mov eax, ecx
0042e833 e818f1ffff               call 0x42d950
0042e838 89c6                     mov esi, eax
0042e83a 89f0                     mov eax, esi
0042e83c 5e                       pop esi
0042e83d 59                       pop ecx
0042e83e c3                       ret 
0042e83f 762b                     jbe 0x42e86c
0042e841 83f802                   cmp eax, 2
0042e844 74eb                     je 0x42e831
0042e846 baf5020000               mov edx, 0x2f5
0042e84b b8ecba5400               mov eax, 0x54baec
0042e850 31db                     xor ebx, ebx
0042e852 e829bdfdff               call 0x40a580
0042e857 8b11                     mov edx, dword ptr [ecx]
0042e859 52                       push edx
0042e85a 6808bb5400               push 0x54bb08
0042e85f e8dcbdfdff               call 0x40a640
0042e864 83c408                   add esp, 8
0042e867 89f0                     mov eax, esi
0042e869 5e                       pop esi
0042e86a 59                       pop ecx
0042e86b c3                       ret 
0042e86c 89c8                     mov eax, ecx
0042e86e e8edf4ffff               call 0x42dd60
0042e873 89c6                     mov esi, eax
0042e875 89f0                     mov eax, esi
0042e877 5e                       pop esi
0042e878 59                       pop ecx
0042e879 c3                       ret 
