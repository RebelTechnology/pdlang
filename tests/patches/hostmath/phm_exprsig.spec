# expr~ with every transcendental function Pd's expr has, on a ramp in [1.1, 5.1) (each
# argument scaled into its function's domain).
ph: obj phasor~ 3
sc: obj *~ 4
of: obj +~ 1.1
ea: obj expr~ exp($v1) + log($v1) + ln($v1) + log10($v1) + pow($v1 \, 1.5) + sin($v1) + cos($v1) + tan($v1)
eb: obj expr~ asin($v1 * 0.19) + acos($v1 * 0.19) + atan($v1) + atan2($v1 \, 2) + sinh($v1) + cosh($v1) + tanh($v1)
ec: obj expr~ asinh($v1) + acosh($v1) + atanh($v1 * 0.19) + cbrt($v1) + erf($v1 * 0.3) + erfc($v1 * 0.3) + expm1($v1) + log1p($v1)
m: obj *~ 0.01
out: obj dac~
ph -> sc
sc -> of
of -> ea
of -> eb
of -> ec
ea -> m
eb -> m
ec -> m
m -> out:0
m -> out:1
