lb: obj loadbang
rd: msg read -resize ../snd/m16.wav t
sf: obj soundfiler
sr: msg \$1
sw: obj swap
dv: obj /
phz: obj print hz
psz: obj print size
pi: obj print info
arr0: array t 155944 0
lb -> rd
rd -> sf
sf:1 -> sr
sf:1 -> pi
sr -> sw:1
sf:0 -> sw
sf:0 -> psz
sw:0 -> dv
sw:1 -> dv:1
dv -> phz
shz: obj s \$0-hz
ssz: obj s \$0-size
rhz: obj r \$0-hz
rsz: obj r \$0-size
ph: obj phasor~
ml: obj *~
tr4: obj tabread4~ t
dac: obj dac~
dv -> shz
sf:0 -> ssz
rhz -> ph
rsz -> ml:1
ph -> ml
ml -> tr4
tr4 -> dac
tr4 -> dac:1
