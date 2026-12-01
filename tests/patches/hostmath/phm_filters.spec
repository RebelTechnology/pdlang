# osc~, cos~ and the filters whose coefficients take maths (vcf~, bp~, lop~, hip~), on a
# sawtooth, with a moving cutoff. In libpd / pdlang mode none of them calls libm (Pd's bp~
# computes its cosine as a polynomial), so those modes only check the two renders are identical.
ph: obj phasor~ 0.5
fr: obj *~ 2000
f0: obj +~ 200
os: obj osc~ 220
cs: obj cos~
sw: obj phasor~ 110
vc: obj vcf~ 4
bp: obj bp~ 800 3
lp: obj lop~ 500
hp: obj hip~ 300
m: obj *~ 0.1
out: obj dac~
ph -> fr
fr -> f0
ph -> cs
sw -> vc
f0 -> vc:1
sw -> bp
sw -> lp
sw -> hp
os -> m
cs -> m
vc -> m
bp -> m
lp -> m
hp -> m
m -> out:0
m -> out:1
