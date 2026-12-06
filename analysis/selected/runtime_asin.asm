; Analyst label: runtime_asin; export span 0x00536040..0x0053605b
; Linear decoding may include padding or neighboring code. Check branch targets and function-based Ghidra output.
00536040 d9c0                     fld st(0)
00536042 d8c8                     fmul st(0)
00536044 d9e8                     fld1 
00536046 dee1                     fsubrp st(1)
00536048 b002                     mov al, 2
0053604a e86b530000               call 0x53b3ba
0053604f 3c00                     cmp al, 0
00536051 7507                     jne 0x53605a
00536053 d9c9                     fxch st(1)
00536055 e859ffffff               call 0x535fb3
0053605a c3                       ret 
