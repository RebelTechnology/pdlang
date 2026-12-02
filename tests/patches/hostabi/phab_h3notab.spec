# A plan with no symbol table: a plain receive into `[+ 1]`, printed. A host symbol is refused (0).
r: obj r h3n @hv_param @20,20
a: obj + 1 @20,60
p: obj print n @20,100
r -> a
a -> p
