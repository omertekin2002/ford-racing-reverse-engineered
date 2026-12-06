; Analyst label: direction_from_angles; export span 0x0042afe0..0x0042b02f
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
0042afe0 55                       push ebp
0042afe1 89e5                     mov ebp, esp
0042afe3 52                       push edx
0042afe4 83ec10                   sub esp, 0x10
0042afe7 89c2                     mov edx, eax
0042afe9 8d45f0                   lea eax, [ebp - 0x10]
0042afec 50                       push eax
0042afed 8d45ec                   lea eax, [ebp - 0x14]
0042aff0 50                       push eax
0042aff1 ff7508                   push dword ptr [ebp + 8]
0042aff4 e8971f0000               call 0x42cf90
0042aff9 8d45f8                   lea eax, [ebp - 8]
0042affc 50                       push eax
0042affd 8d45f4                   lea eax, [ebp - 0xc]
0042b000 50                       push eax
0042b001 ff750c                   push dword ptr [ebp + 0xc]
0042b004 e8871f0000               call 0x42cf90
0042b009 d945f8                   fld dword ptr [ebp - 8]
0042b00c d84dec                   fmul dword ptr [ebp - 0x14]
0042b00f d91a                     fstp dword ptr [edx]
0042b011 8b45f4                   mov eax, dword ptr [ebp - 0xc]
0042b014 894204                   mov dword ptr [edx + 4], eax
0042b017 d945f8                   fld dword ptr [ebp - 8]
0042b01a d84df0                   fmul dword ptr [ebp - 0x10]
0042b01d d95a08                   fstp dword ptr [edx + 8]
0042b020 c7420c00000000           mov dword ptr [edx + 0xc], 0
0042b027 8d65fc                   lea esp, [ebp - 4]
0042b02a 5a                       pop edx
0042b02b 5d                       pop ebp
0042b02c c20800                   ret 8
