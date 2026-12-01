# mtof~ ftom~ dbtorms~ rmstodb~ dbtopow~ powtodb~ exp~ on a ramp: the signal maths objects
# (-fmath=host: hvcc mode's expf / logf / powf, the pd modes' exp / log).
ph: obj phasor~ 3
sc: obj *~ 4
of: obj +~ 1.1
mtof: obj mtof~
ftom: obj ftom~
dbr: obj dbtorms~
rdb: obj rmstodb~
dbp: obj dbtopow~
pdb: obj powtodb~
ex: obj exp~
m1: obj *~ 0.001
m2: obj *~ 0.01
out: obj dac~
ph -> sc
sc -> of
of -> mtof
of -> ftom
of -> dbr
of -> rdb
of -> dbp
of -> pdb
of -> ex
mtof -> m1
ftom -> m2
dbr -> m2
rdb -> m2
dbp -> m2
pdb -> m2
ex -> m2
m1 -> out:0
m2 -> out:1
