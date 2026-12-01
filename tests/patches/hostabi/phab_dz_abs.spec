# The abstraction phab_dollar0 loads twice: a `$0` receive printed under the instance's own `$0`, and the `$0`
# printed at load so the trace names each instance's receive.
l: obj loadbang @120,20
z: obj f \$0 @120,50
q: obj print dz @120,80
r: obj r \$0-x @20,20
p: obj print \$0 @20,60
l -> z
z -> q
r -> p
