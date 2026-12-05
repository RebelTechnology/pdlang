"""Writes the cycle-46 w1-ctlqueue refusal patches (herr/). Each is a shape the run-time queue
REFUSES with a NEW diagnostic (appended after the cycle-45 queue text). Run once from herr/."""
H = "#N canvas 0 0 400 300 10;\n#X obj 10 10 loadbang;\n"
P = {
    # a metro period whose sample count is not a hv_uint32_t at some sr <= 192 kHz
    "q46_r01_metro_period_2pow32": H + "#X obj 10 40 metro 3e+07;\n#X obj 10 70 print tick;\n"
                                     "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
    # a pipe fed by a periodic metro: no compile-time bound of 8 pending messages
    "q46_r02_metro_fed_pipe": H + "#X obj 10 40 metro 5;\n#X obj 10 70 pipe 2;\n#X obj 10 100 print p;\n"
                                "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n",
    # a control receiver with no internal sender (host input) next to a metro
    "q46_r03_host_receiver": H + "#X obj 10 40 metro 5;\n#X obj 10 70 print tick;\n#X obj 100 40 r host;\n"
                               "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 3 0 1 1;\n",
    # a `;` remote send from a metro dispatch (B39)
    "q46_r04_remote_send_from_metro": H + "#X obj 10 40 metro 5;\n#X msg 10 70 1 \\; dst 2;\n#X obj 100 40 r dst;\n"
                                        "#X obj 100 70 print got;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
                                        "#X connect 3 0 4 0;\n",
    # a unop on a run-time value (a counter) inside a metro dispatch
    "q46_r05_runtime_unop": H + "#X obj 10 40 metro 5;\n#X obj 10 70 f;\n#X obj 60 70 + 1;\n#X obj 10 100 sqrt;\n"
                              "#X obj 10 130 print s;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
                              "#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n",
    # a binop the run-time dispatch does not evaluate (pow) on a run-time value
    "q46_r06_runtime_pow": H + "#X obj 10 40 metro 5;\n#X obj 10 70 f;\n#X obj 60 70 + 1;\n#X obj 10 100 pow 2;\n"
                             "#X obj 10 130 print p;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n#X connect 2 0 3 0;\n"
                             "#X connect 3 0 2 1;\n#X connect 2 0 4 0;\n#X connect 4 0 5 0;\n",
    # a symbol stored by `f` in a metro dispatch
    "q46_r07_symbol_into_f": H + "#X obj 10 40 metro 5;\n#X msg 10 70 symbol dog;\n#X obj 10 100 f;\n"
                               "#X obj 10 130 print v;\n#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n"
                               "#X connect 2 0 3 0;\n#X connect 3 0 4 0;\n",
    # metro with a unit arg (Pd's `metro 1 120 permin`): hvcc's libs/pd/metro.pd has one @hv_arg
    "q46_r08_metro_unit_args": H + "#X obj 10 40 metro 1 120 permin;\n#X obj 10 70 print tick;\n"
                                 "#X connect 0 0 1 0;\n#X connect 1 0 2 0;\n",
}
for k, v in P.items():
    open(k + ".pd", "w").write(v)
