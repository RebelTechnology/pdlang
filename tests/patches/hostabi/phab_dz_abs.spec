# The abstraction phab_dollar0 loads twice: a `$0` receive printed under the instance's argument.
r: obj r \$0-x @20,20
p: obj print \$1 @20,60
r -> p
