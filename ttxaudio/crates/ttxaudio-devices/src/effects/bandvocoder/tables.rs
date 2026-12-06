//! The band layouts and control laws of `bandvocoder`, written by
//! `examples/bandvocoder_tables.rs`: do not edit.
//!
//! Source: `~/devel/synthesizer-reference/vocoder/design.md` sections 4, 5, 6
//! and 8 (DEC-7772): the bands' span, counts and slopes, the followers'
//! proportions, the unvoiced measure's bands and the controllers' laws. The
//! sections are the poles of the Butterworth band-pass computed here, as
//! `provenance/designs/effects-bench/vocoder_bands.py` computes them.

use super::{Band, Calibration, Layout, Section};

/// The 8 bands, centres 100 Hz to 8000 Hz in steps of 2^0.9031: each
/// band's sections' coefficients, the gain between them in Q31, and its
/// centre's period in microseconds.
#[rustfmt::skip]
const BANDS_8: [Band; 8] = [
    // 100.0 Hz: sections at 79.6 and 125.7 Hz, 2.470 at the centre.
    Band { sections: [Section { gain: 11_183_452, feedback: 476_333_694, solution: 2_142_533_876 }, Section { gain: 17_665_048, feedback: 479_574_492, solution: 2_139_622_638 }], between: 869_429_038, period_microseconds: 10_000 },
    // 187.0 Hz: sections at 148.8 and 235.0 Hz, 2.470 at the centre.
    Band { sections: [Section { gain: 20_914_895, feedback: 481_199_415, solution: 2_138_151_331 }, Section { gain: 33_037_661, feedback: 487_260_798, solution: 2_132_595_199 }], between: 869_497_647, period_microseconds: 5347 },
    // 349.7 Hz: sections at 278.3 and 439.5 Hz, 2.469 at the centre.
    Band { sections: [Section { gain: 39_116_500, feedback: 490_300_217, solution: 2_129_769_311 }, Section { gain: 61_796_640, feedback: 501_640_288, solution: 2_118_995_930 }], between: 869_737_700, period_microseconds: 2859 },
    // 654.0 Hz: sections at 520.4 and 822.0 Hz, 2.467 at the centre.
    Band { sections: [Section { gain: 73_172_847, feedback: 507_328_391, solution: 2_113_458_262 }, Section { gain: 115_646_989, feedback: 528_565_462, solution: 2_092_024_879 }], between: 870_578_502, period_microseconds: 1529 },
    // 1223.2 Hz: sections at 973.2 and 1537.3 Hz, 2.458 at the centre.
    Band { sections: [Section { gain: 136_974_549, feedback: 539_229_242, solution: 2_080_830_557 }, Section { gain: 216_797_344, feedback: 579_140_639, solution: 2_036_588_741 }], between: 873_534_472, period_microseconds: 818 },
    // 2287.4 Hz: sections at 1820.1 and 2874.9 Hz, 2.429 at the centre.
    Band { sections: [Section { gain: 257_029_522, feedback: 599_256_728, solution: 2_013_017_274 }, Section { gain: 408_905_565, feedback: 675_194_750, solution: 1_917_849_314 }], between: 884_063_720, period_microseconds: 437 },
    // 4277.8 Hz: sections at 3403.7 and 5376.3 Hz, 2.326 at the centre.
    Band { sections: [Section { gain: 486_475_165, feedback: 713_979_550, solution: 1_866_351_702 }, Section { gain: 788_472_224, feedback: 864_978_080, solution: 1_657_296_450 }], between: 923_363_059, period_microseconds: 234 },
    // 8000.0 Hz: sections at 6365.4 and 10054.4 Hz, 1.956 at the centre.
    Band { sections: [Section { gain: 950_294_522, feedback: 945_889_228, solution: 1_545_147_713 }, Section { gain: 1_660_005_352, feedback: 1_300_744_643, solution: 1_108_995_453 }], between: 1_098_174_316, period_microseconds: 125 },
];

/// The 12 bands, centres 100 Hz to 8000 Hz in steps of 2^0.5747: each
/// band's sections' coefficients, the gain between them in Q31, and its
/// centre's period in microseconds.
#[rustfmt::skip]
const BANDS_12: [Band; 12] = [
    // 100.0 Hz: sections at 86.7 and 115.3 Hz, 6.219 at the centre.
    Band { sections: [Section { gain: 12_186_117, feedback: 307_482_221, solution: 2_143_999_630 }, Section { gain: 16_211_551, feedback: 309_494_938, solution: 2_142_820_982 }], between: 345_337_101, period_microseconds: 10_000 },
    // 148.9 Hz: sections at 129.1 and 171.8 Hz, 6.218 at the centre.
    Band { sections: [Section { gain: 18_150_108, feedback: 310_464_217, solution: 2_142_248_477 }, Section { gain: 24_145_866, feedback: 313_462_096, solution: 2_140_457_703 }], between: 345_349_609, period_microseconds: 6714 },
    // 221.8 Hz: sections at 192.3 and 255.9 Hz, 6.218 at the centre.
    Band { sections: [Section { gain: 27_033_358, feedback: 314_905_842, solution: 2_139_584_497 }, Section { gain: 35_964_437, feedback: 319_371_381, solution: 2_136_839_487 }], between: 345_377_361, period_microseconds: 4508 },
    // 330.4 Hz: sections at 286.4 and 381.1 Hz, 6.217 at the centre.
    Band { sections: [Section { gain: 40_265_781, feedback: 321_522_053, solution: 2_135_493_751 }, Section { gain: 53_571_143, feedback: 328_174_734, solution: 2_131_234_241 }], between: 345_438_940, period_microseconds: 3027 },
    // 492.1 Hz: sections at 426.6 and 567.6 Hz, 6.214 at the centre.
    Band { sections: [Section { gain: 59_979_979, feedback: 331_379_152, solution: 2_129_130_774 }, Section { gain: 79_808_445, feedback: 341_293_385, solution: 2_122_412_354 }], between: 345_575_635, period_microseconds: 2032 },
    // 732.9 Hz: sections at 635.4 and 845.3 Hz, 6.209 at the centre.
    Band { sections: [Section { gain: 89_361_836, feedback: 346_070_081, solution: 2_119_063_239 }, Section { gain: 118_932_526, feedback: 360_855_426, solution: 2_108_244_007 }], between: 345_879_325, period_microseconds: 1364 },
    // 1091.6 Hz: sections at 946.4 and 1259.0 Hz, 6.197 at the centre.
    Band { sections: [Section { gain: 133_188_184, feedback: 367_983_255, solution: 2_102_788_577 }, Section { gain: 177_357_643, feedback: 390_067_984, solution: 2_084_930_096 }], between: 346_555_284, period_microseconds: 916 },
    // 1625.8 Hz: sections at 1409.5 and 1875.1 Hz, 6.170 at the centre.
    Band { sections: [Section { gain: 198_679_241, feedback: 400_728_783, solution: 2_075_809_779 }, Section { gain: 264_887_668, feedback: 433_832_997, solution: 2_045_539_465 }], between: 348_066_088, period_microseconds: 615 },
    // 2421.4 Hz: sections at 2099.4 and 2792.8 Hz, 6.110 at the centre.
    Band { sections: [Section { gain: 296_941_805, feedback: 449_860_065, solution: 2_029_888_031 }, Section { gain: 396_969_113, feedback: 499_873_719, solution: 1_977_320_917 }], between: 351_474_127, period_microseconds: 413 },
    // 3606.4 Hz: sections at 3126.8 and 4159.6 Hz, 5.976 at the centre.
    Band { sections: [Section { gain: 445_714_800, feedback: 524_246_563, solution: 1_949_889_982 }, Section { gain: 599_527_406, feedback: 601_152_866, solution: 1_857_199_810 }], between: 359_322_640, period_microseconds: 277 },
    // 5371.3 Hz: sections at 4657.0 and 6195.3 Hz, 5.677 at the centre.
    Band { sections: [Section { gain: 675_601_840, feedback: 639_190_083, solution: 1_808_742_563 }, Section { gain: 921_842_879, feedback: 762_310_603, solution: 1_645_882_999 }], between: 378_266_995, period_microseconds: 186 },
    // 8000.0 Hz: sections at 6936.0 and 9227.2 Hz, 5.002 at the centre.
    Band { sections: [Section { gain: 1_047_870_369, feedback: 825_324_347, solution: 1_561_736_442 }, Section { gain: 1_481_550_941, feedback: 1_042_164_633, solution: 1_286_217_238 }], between: 429_317_974, period_microseconds: 125 },
];

/// The 16 bands, centres 100 Hz to 8000 Hz in steps of 2^0.4215: each
/// band's sections' coefficients, the gain between them in Q31, and its
/// centre's period in microseconds.
#[rustfmt::skip]
const BANDS_16: [Band; 16] = [
    // 100.0 Hz: sections at 90.1 and 111.0 Hz, 11.634 at the centre.
    Band { sections: [Section { gain: 12_666_831, feedback: 227_727_743, solution: 2_144_800_522 }, Section { gain: 15_596_305, feedback: 229_192_480, solution: 2_144_159_736 }], between: 184_585_046, period_microseconds: 10_000 },
    // 133.9 Hz: sections at 120.7 and 148.6 Hz, 11.634 at the centre.
    Band { sections: [Section { gain: 16_964_639, feedback: 229_876_648, solution: 2_143_857_832 }, Section { gain: 20_888_172, feedback: 231_838_414, solution: 2_142_983_002 }], between: 184_589_321, period_microseconds: 7467 },
    // 179.4 Hz: sections at 161.6 and 199.0 Hz, 11.633 at the centre.
    Band { sections: [Section { gain: 22_720_844, feedback: 232_754_750, solution: 2_142_569_726 }, Section { gain: 27_975_894, feedback: 235_382_275, solution: 2_141_368_325 }], between: 184_596_990, period_microseconds: 5575 },
    // 240.2 Hz: sections at 216.5 and 266.6 Hz, 11.632 at the centre.
    Band { sections: [Section { gain: 30_430_563, feedback: 236_609_610, solution: 2_140_798_847 }, Section { gain: 37_469_348, feedback: 240_129_002, solution: 2_139_136_665 }], between: 184_610_747, period_microseconds: 4163 },
    // 321.7 Hz: sections at 289.9 and 357.0 Hz, 11.631 at the centre.
    Band { sections: [Section { gain: 40_757_330, feedback: 241_772_993, solution: 2_138_345_427 }, Section { gain: 50_186_139, feedback: 246_487_397, solution: 2_136_024_430 }], between: 184_635_428, period_microseconds: 3108 },
    // 430.9 Hz: sections at 388.3 and 478.1 Hz, 11.628 at the centre.
    Band { sections: [Section { gain: 54_590_840, feedback: 248_689_748, solution: 2_134_913_851 }, Section { gain: 67_223_203, feedback: 255_005_929, solution: 2_131_636_436 }], between: 184_679_718, period_microseconds: 2321 },
    // 577.1 Hz: sections at 520.1 and 640.3 Hz, 11.623 at the centre.
    Band { sections: [Section { gain: 73_125_137, feedback: 257_956_896, solution: 2_130_058_534 }, Section { gain: 90_054_299, feedback: 266_421_478, solution: 2_125_369_088 }], between: 184_759_225, period_microseconds: 1733 },
    // 772.9 Hz: sections at 696.5 and 857.6 Hz, 11.614 at the centre.
    Band { sections: [Section { gain: 97_965_369, feedback: 270_377_013, solution: 2_123_095_316 }, Section { gain: 120_664_401, feedback: 281_726_529, solution: 2_116_283_899 }], between: 184_902_040, period_microseconds: 1294 },
    // 1035.1 Hz: sections at 932.8 and 1148.6 Hz, 11.598 at the centre.
    Band { sections: [Section { gain: 131_275_701, feedback: 287_032_179, solution: 2_112_955_323 }, Section { gain: 161_738_928, feedback: 302_263_792, solution: 2_102_898_595 }], between: 185_158_869, period_microseconds: 966 },
    // 1386.3 Hz: sections at 1249.3 and 1538.3 Hz, 11.569 at the centre.
    Band { sections: [Section { gain: 175_989_333, feedback: 309_388_994, solution: 2_097_943_728 }, Section { gain: 216_939_642, feedback: 329_864_149, solution: 2_082_843_702 }], between: 185_621_684, period_microseconds: 721 },
    // 1856.6 Hz: sections at 1673.2 and 2060.2 Hz, 11.517 at the centre.
    Band { sections: [Section { gain: 236_118_811, feedback: 339_453_734, solution: 2_075_344_398 }, Section { gain: 291_329_156, feedback: 367_058_906, solution: 2_052_306_601 }], between: 186_458_784, period_microseconds: 539 },
    // 2486.6 Hz: sections at 2240.9 and 2759.1 Hz, 11.424 at the centre.
    Band { sections: [Section { gain: 317_242_994, feedback: 380_015_825, solution: 2_040_784_457 }, Section { gain: 392_076_321, feedback: 417_432_489, solution: 2_005_160_278 }], between: 187_982_984, period_microseconds: 402 },
    // 3330.2 Hz: sections at 3001.2 and 3695.3 Hz, 11.256 at the centre.
    Band { sections: [Section { gain: 427_337_886, feedback: 435_063_271, solution: 1_987_252_435 }, Section { gain: 529_750_618, feedback: 486_269_637, solution: 1_931_682_105 }], between: 190_791_897, period_microseconds: 300 },
    // 4460.1 Hz: sections at 4019.5 and 4949.0 Hz, 10.952 at the centre.
    Band { sections: [Section { gain: 578_350_947, feedback: 510_569_801, solution: 1_903_694_637 }, Section { gain: 720_992_279, feedback: 581_890_468, solution: 1_816_905_295 }], between: 196_083_035, period_microseconds: 224 },
    // 5973.3 Hz: sections at 5383.2 and 6628.2 Hz, 10.401 at the centre.
    Band { sections: [Section { gain: 789_569_408, feedback: 616_179_032, solution: 1_773_324_970 }, Section { gain: 994_806_514, feedback: 718_797_585, solution: 1_639_163_103 }], between: 206_459_848, period_microseconds: 167 },
    // 8000.0 Hz: sections at 7209.7 and 8877.0 Hz, 9.402 at the centre.
    Band { sections: [Section { gain: 1_095_907_252, feedback: 769_347_954, solution: 1_572_498_034 }, Section { gain: 1_410_026_874, feedback: 926_407_765, solution: 1_370_880_165 }], between: 228_413_128, period_microseconds: 125 },
];

/// The 20 bands, centres 100 Hz to 8000 Hz in steps of 2^0.3327: each
/// band's sections' coefficients, the gain between them in Q31, and its
/// centre's period in microseconds.
#[rustfmt::skip]
const BANDS_20: [Band; 20] = [
    // 100.0 Hz: sections at 92.1 and 108.5 Hz, 18.716 at the centre.
    Band { sections: [Section { gain: 12_950_122, feedback: 181_384_554, solution: 2_145_298_242 }, Section { gain: 15_255_123, feedback: 182_537_054, solution: 2_144_893_392 }], between: 114_738_581, period_microseconds: 10_000 },
    // 125.9 Hz: sections at 116.0 and 136.7 Hz, 18.716 at the centre.
    Band { sections: [Section { gain: 16_309_460, feedback: 183_064_223, solution: 2_144_706_614 }, Section { gain: 19_212_444, feedback: 184_515_715, solution: 2_144_187_179 }], between: 114_740_527, period_microseconds: 7940 },
    // 158.6 Hz: sections at 146.1 and 172.1 Hz, 18.715 at the centre.
    Band { sections: [Section { gain: 20_540_315, feedback: 185_179_650, solution: 2_143_947_058 }, Section { gain: 24_196_472, feedback: 187_007_729, solution: 2_143_277_735 }], between: 114_743_614, period_microseconds: 6305 },
    // 199.8 Hz: sections at 184.0 and 216.8 Hz, 18.715 at the centre.
    Band { sections: [Section { gain: 25_868_872, feedback: 187_843_929, solution: 2_142_967_579 }, Section { gain: 30_473_718, feedback: 190_146_352, solution: 2_142_100_658 }], between: 114_748_511, period_microseconds: 5006 },
    // 251.6 Hz: sections at 231.8 and 273.0 Hz, 18.713 at the centre.
    Band { sections: [Section { gain: 32_580_102, feedback: 191_199_544, solution: 2_141_697_790 }, Section { gain: 38_380_017, feedback: 194_099_501, solution: 2_140_568_064 }], between: 114_756_279, period_microseconds: 3975 },
    // 316.8 Hz: sections at 291.9 and 343.9 Hz, 18.711 at the centre.
    Band { sections: [Section { gain: 41_033_125, feedback: 195_426_055, solution: 2_140_041_308 }, Section { gain: 48_338_692, feedback: 199_078_839, solution: 2_138_558_583 }], between: 114_768_603, period_microseconds: 3156 },
    // 399.0 Hz: sections at 367.6 and 433.1 Hz, 18.708 at the centre.
    Band { sections: [Section { gain: 51_680_678, feedback: 200_749_832, solution: 2_137_864_561 }, Section { gain: 60_883_626, feedback: 205_351_306, solution: 2_135_902_551 }], between: 114_788_155, period_microseconds: 2506 },
    // 502.5 Hz: sections at 463.0 and 545.4 Hz, 18.703 at the centre.
    Band { sections: [Section { gain: 65_093_851, feedback: 207_456_419, solution: 2_134_980_167 }, Section { gain: 76_688_693, feedback: 213_253_839, solution: 2_132_359_916 }], between: 114_819_183, period_microseconds: 1990 },
    // 632.9 Hz: sections at 583.1 and 686.9 Hz, 18.695 at the centre.
    Band { sections: [Section { gain: 81_993_712, feedback: 215_906_349, solution: 2_131_122_094 }, Section { gain: 96_605_568, feedback: 223_212_277, solution: 2_127_587_095 }], between: 114_868_437, period_microseconds: 1580 },
    // 797.0 Hz: sections at 734.3 and 865.0 Hz, 18.682 at the centre.
    Band { sections: [Section { gain: 103_292_040, feedback: 226_555_513, solution: 2_125_908_375 }, Section { gain: 121_712_859, feedback: 235_765_922, solution: 2_121_087_152 }], between: 114_946_662, period_microseconds: 1255 },
    // 1003.8 Hz: sections at 924.8 and 1089.4 Hz, 18.662 at the centre.
    Band { sections: [Section { gain: 130_144_478, feedback: 239_981_732, solution: 2_118_785_023 }, Section { gain: 153_381_006, feedback: 251_599_996, solution: 2_112_134_893 }], between: 115_070_996, period_microseconds: 996 },
    // 1264.1 Hz: sections at 1164.7 and 1372.0 Hz, 18.630 at the centre.
    Band { sections: [Section { gain: 164_021_173, feedback: 256_920_079, solution: 2_108_941_775 }, Section { gain: 193_360_113, feedback: 271_589_549, solution: 2_099_664_685 }], between: 115_268_860, period_microseconds: 791 },
    // 1592.0 Hz: sections at 1466.8 and 1727.9 Hz, 18.579 at the centre.
    Band { sections: [Section { gain: 206_803_227, feedback: 278_311_106, solution: 2_095_186_172 }, Section { gain: 243_902_932, feedback: 296_860_959, solution: 2_082_103_969 }], between: 115_584_362, period_microseconds: 628 },
    // 2005.0 Hz: sections at 1847.3 and 2176.1 Hz, 18.499 at the centre.
    Band { sections: [Section { gain: 260_919_359, feedback: 305_369_173, solution: 2_075_757_361 }, Section { gain: 307_945_041, feedback: 328_882_013, solution: 2_057_130_070 }], between: 116_089_017, period_microseconds: 499 },
    // 2525.1 Hz: sections at 2326.5 and 2740.6 Hz, 18.370 at the centre.
    Band { sections: [Section { gain: 329_549_201, feedback: 339_684_094, solution: 2_048_055_913 }, Section { gain: 389_384_134, feedback: 369_601_560, solution: 2_021_324_608 }], between: 116_900_261, period_microseconds: 396 },
    // 3180.1 Hz: sections at 2930.0 and 3451.5 Hz, 18.166 at the centre.
    Band { sections: [Section { gain: 416_944_251, feedback: 383_381_618, solution: 2_008_264_056 }, Section { gain: 493_542_601, feedback: 421_680_793, solution: 1_969_704_880 }], between: 118_214_762, period_microseconds: 314 },
    // 4005.0 Hz: sections at 3690.0 and 4346.8 Hz, 17.840 at the centre.
    Band { sections: [Section { gain: 528_970_510, feedback: 439_394_748, solution: 1_950_840_692 }, Section { gain: 627_992_085, feedback: 488_905_536, solution: 1_895_140_866 }], between: 120_372_015, period_microseconds: 250 },
    // 5043.9 Hz: sections at 4647.2 and 5474.4 Hz, 17.320 at the centre.
    Band { sections: [Section { gain: 674_097_816, feedback: 511_958_401, solution: 1_867_916_959 }, Section { gain: 804_146_524, feedback: 576_982_755, solution: 1_787_754_130 }], between: 123_985_727, period_microseconds: 198 },
    // 6352.2 Hz: sections at 5852.7 and 6894.4 Hz, 16.488 at the centre.
    Band { sections: [Section { gain: 865_359_675, feedback: 607_589_330, solution: 1_748_733_628 }, Section { gain: 1_040_634_404, feedback: 695_226_695, solution: 1_634_611_214 }], between: 130_244_807, period_microseconds: 157 },
    // 8000.0 Hz: sections at 7370.9 and 8682.8 Hz, 15.155 at the centre.
    Band { sections: [Section { gain: 1_124_627_448, feedback: 737_223_217, solution: 1_579_536_798 }, Section { gain: 1_371_288_392, feedback: 860_553_689, solution: 1_420_507_053 }], between: 141_701_744, period_microseconds: 125 },
];

/// The 24 bands, centres 100 Hz to 8000 Hz in steps of 2^0.2749: each
/// band's sections' coefficients, the gain between them in Q31, and its
/// centre's period in microseconds.
#[rustfmt::skip]
const BANDS_24: [Band; 24] = [
    // 100.0 Hz: sections at 93.5 and 107.0 Hz, 27.465 at the centre.
    Band { sections: [Section { gain: 13_137_154, feedback: 151_111_957, solution: 2_145_636_394 }, Section { gain: 15_037_935, feedback: 152_062_347, solution: 2_145_356_099 }], between: 78_189_789, period_microseconds: 10_000 },
    // 121.0 Hz: sections at 113.1 and 129.4 Hz, 27.465 at the centre.
    Band { sections: [Section { gain: 15_894_500, feedback: 152_490_630, solution: 2_145_228_714 }, Section { gain: 18_194_266, feedback: 153_640_513, solution: 2_144_883_403 }], between: 78_190_834, period_microseconds: 8265 },
    // 146.4 Hz: sections at 136.8 and 156.6 Hz, 27.464 at the centre.
    Band { sections: [Section { gain: 19_230_633, feedback: 154_158_696, solution: 2_144_726_223 }, Section { gain: 22_013_161, feedback: 155_549_960, solution: 2_144_299_392 }], between: 78_192_364, period_microseconds: 6831 },
    // 177.1 Hz: sections at 165.5 and 189.5 Hz, 27.463 at the centre.
    Band { sections: [Section { gain: 23_267_087, feedback: 156_176_923, solution: 2_144_104_750 }, Section { gain: 26_633_762, feedback: 157_860_261, solution: 2_143_575_110 }], between: 78_194_604, period_microseconds: 5646 },
    // 214.3 Hz: sections at 200.3 and 229.3 Hz, 27.462 at the centre.
    Band { sections: [Section { gain: 28_150_942, feedback: 158_618_851, solution: 2_143_333_079 }, Section { gain: 32_224_477, feedback: 160_655_618, solution: 2_142_672_952 }], between: 78_197_883, period_microseconds: 4667 },
    // 259.2 Hz: sections at 242.3 and 277.4 Hz, 27.460 at the centre.
    Band { sections: [Section { gain: 34_060_225, feedback: 161_573_492, solution: 2_142_370_569 }, Section { gain: 38_989_175, feedback: 164_037_967, solution: 2_141_543_659 }], between: 78_202_684, period_microseconds: 3857 },
    // 313.7 Hz: sections at 293.2 and 335.6 Hz, 27.458 at the centre.
    Band { sections: [Section { gain: 41_210_459, feedback: 165_148_609, solution: 2_141_163_860 }, Section { gain: 47_174_707, feedback: 168_130_733, solution: 2_140_122_168 }], between: 78_209_712, period_microseconds: 3188 },
    // 379.5 Hz: sections at 354.7 and 406.0 Hz, 27.454 at the centre.
    Band { sections: [Section { gain: 49_862_634, feedback: 169_474_697, solution: 2_139_642_286 }, Section { gain: 57_080_091, feedback: 173_083_425, solution: 2_138_321_792 }], between: 78_220_002, period_microseconds: 2635 },
    // 459.1 Hz: sections at 429.1 and 491.2 Hz, 27.449 at the centre.
    Band { sections: [Section { gain: 60_332_936, feedback: 174_709_848, solution: 2_137_711_474 }, Section { gain: 69_067_722, feedback: 179_077_241, solution: 2_136_026_083 }], between: 78_235_072, period_microseconds: 2178 },
    // 555.5 Hz: sections at 519.2 and 594.3 Hz, 27.441 at the centre.
    Band { sections: [Section { gain: 73_004_645, feedback: 181_045_702, solution: 2_135_244_349 }, Section { gain: 83_577_163, feedback: 186_331_961, solution: 2_133_077_368 }], between: 78_257_143, period_microseconds: 1800 },
    // 672.1 Hz: sections at 628.2 and 719.1 Hz, 27.430 at the centre.
    Band { sections: [Section { gain: 88_342_793, feedback: 188_714_776, solution: 2_132_068_473 }, Section { gain: 101_142_190, feedback: 195_114_475, solution: 2_129_260_604 }], between: 78_289_479, period_microseconds: 1488 },
    // 813.2 Hz: sections at 760.0 and 870.0 Hz, 27.413 at the centre.
    Band { sections: [Section { gain: 106_912_327, feedback: 197_999_543, solution: 2_127_948_204 }, Section { gain: 122_412_089, feedback: 205_749_424, solution: 2_124_280_598 }], between: 78_336_869, period_microseconds: 1230 },
    // 983.8 Hz: sections at 919.5 and 1052.6 Hz, 27.389 at the centre.
    Band { sections: [Section { gain: 129_400_873, feedback: 209_243_816, solution: 2_122_559_520 }, Section { gain: 148_178_590, feedback: 218_632_675, solution: 2_117_729_922 }], between: 78_406_365, period_microseconds: 1016 },
    // 1190.3 Hz: sections at 1112.5 and 1273.5 Hz, 27.354 at the centre.
    Band { sections: [Section { gain: 156_647_678, feedback: 222_867_219, solution: 2_115_454_593 }, Section { gain: 179_410_577, feedback: 234_248_668, solution: 2_109_043_854 }], between: 78_508_360, period_microseconds: 840 },
    // 1440.1 Hz: sections at 1346.0 and 1540.8 Hz, 27.301 at the centre.
    Band { sections: [Section { gain: 189_681_117, feedback: 239_383_938, solution: 2_106_012_101 }, Section { gain: 217_299_852, feedback: 253_193_306, solution: 2_097_437_468 }], between: 78_658_235, period_microseconds: 694 },
    // 1742.4 Hz: sections at 1628.6 and 1864.2 Hz, 27.225 at the centre.
    Band { sections: [Section { gain: 229_768_561, feedback: 259_427_660, solution: 2_093_368_016 }, Section { gain: 263_323_320, feedback: 276_205_040, solution: 2_081_818_629 }], between: 78_878_860, period_microseconds: 574 },
    // 2108.1 Hz: sections at 1970.4 and 2255.4 Hz, 27.113 at the centre.
    Band { sections: [Section { gain: 278_484_800, feedback: 283_785_780, solution: 2_076_320_242 }, Section { gain: 319_330_594, feedback: 304_208_677, solution: 2_060_669_457 }], between: 79_204_484, period_microseconds: 474 },
    // 2550.5 Hz: sections at 2383.9 and 2728.8 Hz, 26.949 at the centre.
    Band { sections: [Section { gain: 337_809_577, feedback: 313_448_168, solution: 2_053_199_411 }, Section { gain: 387_672_736, feedback: 338_379_748, solution: 2_031_888_462 }], between: 79_686_930, period_microseconds: 392 },
    // 3085.8 Hz: sections at 2884.2 and 3301.5 Hz, 26.708 at the centre.
    Band { sections: [Section { gain: 410_272_816, feedback: 349_679_788, solution: 2_021_698_347 }, Section { gain: 471_400_480, feedback: 380_243_620, solution: 1_992_587_830 }], between: 80_405_778, period_microseconds: 324 },
    // 3733.5 Hz: sections at 3489.6 and 3994.5 Hz, 26.354 at the centre.
    Band { sections: [Section { gain: 499_181_455, feedback: 394_134_107, solution: 1_978_656_196 }, Section { gain: 574_585_282, feedback: 431_836_021, solution: 1_938_848_488 }], between: 81_485_843, period_microseconds: 268 },
    // 4517.1 Hz: sections at 4222.0 and 4832.9 Hz, 25.833 at the centre.
    Band { sections: [Section { gain: 608_992_516, feedback: 449_039_638, solution: 1_919_804_197 }, Section { gain: 702_868_174, feedback: 495_977_467, solution: 1_865_456_331 }], between: 83_128_812, period_microseconds: 221 },
    // 5465.2 Hz: sections at 5108.1 and 5847.2 Hz, 25.066 at the centre.
    Band { sections: [Section { gain: 745_961_546, feedback: 517_524_153, solution: 1_839_506_401 }, Section { gain: 864_455_474, feedback: 576_771_117, solution: 1_765_688_442 }], between: 85_674_467, period_microseconds: 183 },
    // 6612.2 Hz: sections at 6180.2 and 7074.4 Hz, 23.933 at the centre.
    Band { sections: [Section { gain: 919_341_256, feedback: 604_214_008, solution: 1_730_584_805 }, Section { gain: 1_072_053_170, feedback: 680_569_965, solution: 1_631_309_966 }], between: 89_729_251, period_microseconds: 151 },
    // 8000.0 Hz: sections at 7477.3 and 8559.2 Hz, 22.262 at the centre.
    Band { sections: [Section { gain: 1_143_763_070, feedback: 716_424_915, solution: 1_584_429_717 }, Section { gain: 1_346_955_051, feedback: 818_020_905, solution: 1_453_117_539 }], between: 96_465_045, period_microseconds: 125 },
];

/// The 32 bands, centres 100 Hz to 8000 Hz in steps of 2^0.2039: each
/// band's sections' coefficients, the gain between them in Q31, and its
/// centre's period in microseconds.
#[rustfmt::skip]
const BANDS_32: [Band; 32] = [
    // 100.0 Hz: sections at 95.1 and 105.1 Hz, 49.962 at the centre.
    Band { sections: [Section { gain: 13_369_135, feedback: 113_963_826, solution: 2_146_065_624 }, Section { gain: 14_776_996, feedback: 114_667_756, solution: 2_145_906_732 }], between: 42_982_533, period_microseconds: 10_000 },
    // 115.2 Hz: sections at 109.6 and 121.1 Hz, 49.961 at the centre.
    Band { sections: [Section { gain: 15_399_093, feedback: 114_978_805, solution: 2_145_835_942 }, Section { gain: 17_020_738, feedback: 115_789_627, solution: 2_145_649_742 }], between: 42_982_936, period_microseconds: 8682 },
    // 132.7 Hz: sections at 126.2 and 139.5 Hz, 49.961 at the centre.
    Band { sections: [Section { gain: 17_737_303, feedback: 116_147_910, solution: 2_145_566_696 }, Section { gain: 19_605_204, feedback: 117_081_860, solution: 2_145_348_003 }], between: 42_983_470, period_microseconds: 7537 },
    // 152.8 Hz: sections at 145.4 and 160.7 Hz, 49.960 at the centre.
    Band { sections: [Section { gain: 20_430_585, feedback: 117_494_551, solution: 2_145_250_349 }, Section { gain: 22_582_151, feedback: 118_570_334, solution: 2_144_992_856 }], between: 42_984_180, period_microseconds: 6544 },
    // 176.0 Hz: sections at 167.4 and 185.1 Hz, 49.959 at the centre.
    Band { sections: [Section { gain: 23_532_881, feedback: 119_045_698, solution: 2_144_877_725 }, Section { gain: 26_011_208, feedback: 120_284_862, solution: 2_144_573_717 }], between: 42_985_121, period_microseconds: 5681 },
    // 202.7 Hz: sections at 192.8 and 213.2 Hz, 49.957 at the centre.
    Band { sections: [Section { gain: 27_106_333, feedback: 120_832_425, solution: 2_144_437_592 }, Section { gain: 29_961_080, feedback: 122_259_798, solution: 2_144_077_591 }], between: 42_986_370, period_microseconds: 4932 },
    // 233.5 Hz: sections at 222.1 and 245.5 Hz, 49.955 at the centre.
    Band { sections: [Section { gain: 31_222_545, feedback: 122_890_531, solution: 2_143_916_141 }, Section { gain: 34_510_931, feedback: 124_534_724, solution: 2_143_488_448 }], between: 42_988_028, period_microseconds: 4282 },
    // 269.0 Hz: sections at 255.9 and 282.8 Hz, 49.953 at the centre.
    Band { sections: [Section { gain: 35_964_026, feedback: 125_261_271, solution: 2_143_296_314 }, Section { gain: 39_751_991, feedback: 127_155_254, solution: 2_142_786_412 }], between: 42_990_227, period_microseconds: 3718 },
    // 309.8 Hz: sections at 294.7 and 325.7 Hz, 49.949 at the centre.
    Band { sections: [Section { gain: 41_425_863, feedback: 127_992_190, solution: 2_142_556_930 }, Section { gain: 45_789_415, feedback: 130_173_966, solution: 2_141_946_729 }], between: 42_993_145, period_microseconds: 3228 },
    // 356.9 Hz: sections at 339.4 and 375.2 Hz, 49.945 at the centre.
    Band { sections: [Section { gain: 47_717_663, feedback: 131_138_090, solution: 2_141_671_574 }, Section { gain: 52_744_429, feedback: 133_651_473, solution: 2_140_938_420 }], between: 42_997_017, period_microseconds: 2802 },
    // 411.1 Hz: sections at 391.0 and 432.2 Hz, 49.939 at the centre.
    Band { sections: [Section { gain: 54_965_795, feedback: 134_762_156, solution: 2_140_607_144 }, Section { gain: 60_756_833, feedback: 137_657_675, solution: 2_139_722_548 }], between: 43_002_155, period_microseconds: 2433 },
    // 473.5 Hz: sections at 450.3 and 497.8 Hz, 49.931 at the centre.
    Band { sections: [Section { gain: 63_316_004, feedback: 138_937_260, solution: 2_139_321_985 }, Section { gain: 69_987_903, feedback: 142_273_210, solution: 2_138_249_967 }], between: 43_008_974, period_microseconds: 2112 },
    // 545.4 Hz: sections at 518.7 and 573.4 Hz, 49.921 at the centre.
    Band { sections: [Section { gain: 72_936_448, feedback: 143_747_482, solution: 2_137_763_458 }, Section { gain: 80_623_790, feedback: 147_591_153, solution: 2_136_458_403 }], between: 43_018_026, period_microseconds: 1834 },
    // 628.2 Hz: sections at 597.5 and 660.4 Hz, 49.907 at the centre.
    Band { sections: [Section { gain: 84_021_255, feedback: 149_289_886, solution: 2_135_864_787 }, Section { gain: 92_879_499, feedback: 153_719_008, solution: 2_134_268_660 }], between: 43_030_042, period_microseconds: 1592 },
    // 723.5 Hz: sections at 688.2 and 760.7 Hz, 49.888 at the centre.
    Band { sections: [Section { gain: 96_794_694, feedback: 155_676_605, solution: 2_133_540_971 }, Section { gain: 107_003_583, feedback: 160_781_050, solution: 2_131_579_697 }], between: 43_045_996, period_microseconds: 1382 },
    // 833.4 Hz: sections at 792.7 and 876.2 Hz, 49.864 at the centre.
    Band { sections: [Section { gain: 111_516_112, feedback: 163_037_314, solution: 2_130_683_472 }, Section { gain: 123_283_715, feedback: 168_921_116, solution: 2_128_262_246 }], between: 43_067_184, period_microseconds: 1200 },
    // 959.9 Hz: sections at 913.1 and 1009.2 Hz, 49.831 at the centre.
    Band { sections: [Section { gain: 128_485_796, feedback: 171_522_156, solution: 2_127_153_319 }, Section { gain: 142_053_366, feedback: 178_305_941, solution: 2_124_150_524 }], between: 43_095_334, period_microseconds: 1042 },
    // 1105.7 Hz: sections at 1051.7 and 1162.4 Hz, 49.788 at the centre.
    Band { sections: [Section { gain: 148_052_027, feedback: 181_305_272, solution: 2_122_772_186 }, Section { gain: 163_699_886, feedback: 189_129_201, solution: 2_119_031_527 }], between: 43_132_749, period_microseconds: 904 },
    // 1273.6 Hz: sections at 1211.4 and 1338.9 Hz, 49.730 at the centre.
    Band { sections: [Section { gain: 170_619_645, feedback: 192_589_080, solution: 2_117_310_850 }, Section { gain: 188_674_418, feedback: 201_616_467, solution: 2_112_631_225 }], between: 43_182_508, period_microseconds: 785 },
    // 1466.9 Hz: sections at 1395.3 and 1542.2 Hz, 49.654 at the centre.
    Band { sections: [Section { gain: 196_660_603, feedback: 205_609_560, solution: 2_110_474_336 }, Section { gain: 217_504_260, feedback: 216_031_388, solution: 2_104_596_832 }], between: 43_248_738, period_microseconds: 682 },
    // 1689.7 Hz: sections at 1607.2 and 1776.4 Hz, 49.553 at the centre.
    Band { sections: [Section { gain: 226_727_194, feedback: 220_642_855, solution: 2_101_882_869 }, Section { gain: 250_808_557, feedback: 232_683_537, solution: 2_094_474_199 }], between: 43_336_980, period_microseconds: 592 },
    // 1946.2 Hz: sections at 1851.2 and 2046.1 Hz, 49.419 at the centre.
    Band { sections: [Section { gain: 261_468_940, feedback: 238_013_728, solution: 2_091_047_638 }, Section { gain: 289_318_647, feedback: 251_938_582, solution: 2_081_679_211 }], between: 43_454_718, period_microseconds: 514 },
    // 2241.7 Hz: sections at 2132.3 and 2356.8 Hz, 49.241 at the centre.
    Band { sections: [Section { gain: 301_654_630, feedback: 258_106_573, solution: 2_077_340_225 }, Section { gain: 333_905_061, feedback: 274_231_789, solution: 2_065_462_040 }], between: 43_612_102, period_microseconds: 446 },
    // 2582.1 Hz: sections at 2456.0 and 2714.6 Hz, 49.004 at the centre.
    Band { sections: [Section { gain: 348_201_786, feedback: 281_380_151, solution: 2_059_954_569 }, Section { gain: 385_614_268, feedback: 300_086_392, solution: 2_044_863_197 }], between: 43_823_002, period_microseconds: 387 },
    // 2974.1 Hz: sections at 2828.9 and 3126.8 Hz, 48.689 at the centre.
    Band { sections: [Section { gain: 402_217_062, feedback: 308_387_789, solution: 2_037_860_474 }, Section { gain: 445_720_038, feedback: 330_139_277, solution: 2_018_660_780 }], between: 44_106_550, period_microseconds: 336 },
    // 3425.7 Hz: sections at 3258.4 and 3601.6 Hz, 48.270 at the centre.
    Band { sections: [Section { gain: 465_053_174, feedback: 339_805_845, solution: 2_009_748_305 }, Section { gain: 515_797_272, feedback: 365_177_894, solution: 1_985_309_369 }], between: 44_489_448, period_microseconds: 292 },
    // 3945.8 Hz: sections at 3753.2 and 4148.4 Hz, 47.712 at the centre.
    Band { sections: [Section { gain: 538_391_423, feedback: 376_474_970, solution: 1_973_965_809 }, Section { gain: 597_831_297, feedback: 406_194_907, solution: 1_942_873_184 }], between: 45_009_552, period_microseconds: 253 },
    // 4545.0 Hz: sections at 4323.0 and 4778.3 Hz, 46.969 at the centre.
    Band { sections: [Section { gain: 624_364_958, feedback: 419_461_737, solution: 1_928_450_596 }, Section { gain: 694_384_807, feedback: 454_471_662, solution: 1_888_960_121 }], between: 45_721_611, period_microseconds: 220 },
    // 5235.0 Hz: sections at 4979.4 and 5503.8 Hz, 45.978 at the centre.
    Band { sections: [Section { gain: 725_748_848, feedback: 470_153_682, solution: 1_870_666_588 }, Section { gain: 808_861_637, feedback: 511_710_077, solution: 1_820_670_304 }], between: 46_706_836, period_microseconds: 191 },
    // 6029.9 Hz: sections at 5735.5 and 6339.4 Hz, 44.656 at the centre.
    Band { sections: [Section { gain: 846_263_629, feedback: 530_411_073, solution: 1_797_560_928 }, Section { gain: 945_939_800, feedback: 580_249_158, solution: 1_734_584_687 }], between: 48_089_634, period_microseconds: 166 },
    // 6945.4 Hz: sections at 6606.3 and 7302.0 Hz, 42.891 at the centre.
    Band { sections: [Section { gain: 991_079_739, feedback: 602_819_128, solution: 1_705_571_600 }, Section { gain: 1_112_314_634, feedback: 663_436_575, solution: 1_626_838_552 }], between: 50_068_484, period_microseconds: 144 },
    // 8000.0 Hz: sections at 7609.4 and 8410.7 Hz, 40.536 at the centre.
    Band { sections: [Section { gain: 1_167_695_850, feedback: 691_127_183, solution: 1_590_738_189 }, Section { gain: 1_318_044_119, feedback: 766_301_318, solution: 1_493_355_340 }], between: 52_976_692, period_microseconds: 125 },
];

/// The layout of each band count, in the order of controller 104's ranges.
#[rustfmt::skip]
pub const LAYOUTS: [Layout; 6] = [
    // 8 bands: Q 2.281; 4 bands to 1100 Hz, from band 6 at 3000 Hz and above.
    Layout { bands: &BANDS_8, low_bands: 4, high_first: 6, bands_per_octave: 72_565, ring_samples: 8761 },
    // 12 bands: Q 3.563; 7 bands to 1100 Hz, from band 9 at 3000 Hz and above.
    Layout { bands: &BANDS_12, low_bands: 7, high_first: 9, bands_per_octave: 114_031, ring_samples: 12_557 },
    // 16 bands: Q 4.850; 9 bands to 1100 Hz, from band 12 at 3000 Hz and above.
    Layout { bands: &BANDS_16, low_bands: 9, high_first: 12, bands_per_octave: 155_497, ring_samples: 16_445 },
    // 20 bands: Q 6.139; 11 bands to 1100 Hz, from band 15 at 3000 Hz and above.
    Layout { bands: &BANDS_20, low_bands: 11, high_first: 15, bands_per_octave: 196_963, ring_samples: 20_360 },
    // 24 bands: Q 7.429; 13 bands to 1100 Hz, from band 18 at 3000 Hz and above.
    Layout { bands: &BANDS_24, low_bands: 13, high_first: 18, bands_per_octave: 238_429, ring_samples: 24_287 },
    // 32 bands: Q 10.009; 17 bands to 1100 Hz, from band 25 at 3000 Hz and above.
    Layout { bands: &BANDS_32, low_bands: 17, high_first: 25, bands_per_octave: 321_360, ring_samples: 32_155 },
];

/// The left shift of the upper word of a rectified band sample's product
/// with [`RECTIFIER_GAIN`].
pub const RECTIFIER_SHIFT: u32 = 10;
/// The gain, in units of 2^-(32 − 10), that makes a band sample's magnitude a
/// level in Q28 whose mean is one for a full-scale sine at the band's centre,
/// before the follower's calibration ([`FOLLOWER`]): π/2 times 2^(28 − 23).
pub const RECTIFIER_GAIN: u32 = 210_828_714;
/// The bits of an effect signal's full scale this table was made for.
pub const FULL_SCALE_BITS: u32 = 23;

/// The lowest octave of [`FOLLOWER`]'s ratio.
pub const FOLLOWER_LOWEST_OCTAVE: i32 = -2;
/// Steps of [`FOLLOWER`] in each octave, as a shift.
pub const FOLLOWER_STEPS_SHIFT: u32 = 3;
/// The follower's calibration for the ratio ρ of the release to the attack asked,
/// ρ = 2^o × (1 + s ÷ 8) at entry (o − [`FOLLOWER_LOWEST_OCTAVE`]) × 8 + s: the
/// share of the attack asked that the first stage's time constant takes, Q30,
/// and the gain that makes a sine's settled level its mean, Q28. Computed on
/// the follower's equation averaged over each cycle, its ripple taken as small.
#[rustfmt::skip]
pub const FOLLOWER: [Calibration; 121] = [
    Calibration { attack: 2_299_669_298, level: 494_285_127 }, // ρ 0.2500: k 0.1167
    Calibration { attack: 2_122_632_858, level: 461_474_379 }, // ρ 0.2812: k 0.1423
    Calibration { attack: 1_980_498_025, level: 435_155_925 }, // ρ 0.3125: k 0.1694
    Calibration { attack: 1_863_770_003, level: 413_561_986 }, // ρ 0.3438: k 0.1980
    Calibration { attack: 1_766_118_240, level: 395_514_061 }, // ρ 0.3750: k 0.2280
    Calibration { attack: 1_683_159_155, level: 380_196_218 }, // ρ 0.4062: k 0.2592
    Calibration { attack: 1_611_760_632, level: 367_025_565 }, // ρ 0.4375: k 0.2915
    Calibration { attack: 1_549_624_824, level: 355_574_551 }, // ρ 0.4688: k 0.3248
    Calibration { attack: 1_495_027_474, level: 345_522_417 }, // ρ 0.5000: k 0.3591
    Calibration { attack: 1_403_463_200, level: 328_687_713 }, // ρ 0.5625: k 0.4303
    Calibration { attack: 1_329_584_202, level: 315_130_082 }, // ρ 0.6250: k 0.5047
    Calibration { attack: 1_268_620_024, level: 303_963_075 }, // ρ 0.6875: k 0.5819
    Calibration { attack: 1_217_383_985, level: 294_594_898 }, // ρ 0.7500: k 0.6615
    Calibration { attack: 1_173_664_935, level: 286_615_181 }, // ρ 0.8125: k 0.7433
    Calibration { attack: 1_135_879_579, level: 279_730_277 }, // ρ 0.8750: k 0.8271
    Calibration { attack: 1_102_863_737, level: 273_724_423 }, // ρ 0.9375: k 0.9127
    Calibration { attack: 1_073_741_824, level: 268_435_456 }, // ρ 1.0000: k 1.0000
    Calibration { attack: 1_024_641_261, level: 259_538_463 }, // ρ 1.1250: k 1.1789
    Calibration { attack: 984_756_929, level: 252_332_868 }, // ρ 1.2500: k 1.3630
    Calibration { attack: 951_641_581, level: 246_366_912 }, // ρ 1.3750: k 1.5514
    Calibration { attack: 923_652_794, level: 241_337_873 }, // ρ 1.5000: k 1.7437
    Calibration { attack: 899_645_749, level: 237_035_070 }, // ρ 1.6250: k 1.9395
    Calibration { attack: 878_797_067, level: 233_307_207 }, // ρ 1.7500: k 2.1382
    Calibration { attack: 860_498_756, level: 230_042_736 }, // ρ 1.8750: k 2.3397
    Calibration { attack: 844_291_658, level: 227_157_538 }, // ρ 2.0000: k 2.5435
    Calibration { attack: 816_813_623, level: 222_280_370 }, // ρ 2.2500: k 2.9577
    Calibration { attack: 794_341_457, level: 218_306_597 }, // ρ 2.5000: k 3.3793
    Calibration { attack: 775_571_241, level: 214_998_799 }, // ρ 2.7500: k 3.8072
    Calibration { attack: 759_622_179, level: 212_197_022 }, // ρ 3.0000: k 4.2406
    Calibration { attack: 745_876_646, level: 209_789_387 }, // ρ 3.2500: k 4.6786
    Calibration { attack: 733_887_982, level: 207_695_180 }, // ρ 3.5000: k 5.1208
    Calibration { attack: 723_324_679, level: 205_854_631 }, // ρ 3.7500: k 5.5667
    Calibration { attack: 713_935_196, level: 204_222_489 }, // ρ 4.0000: k 6.0159
    Calibration { attack: 697_941_116, level: 201_451_248 }, // ρ 4.5000: k 6.9230
    Calibration { attack: 684_787_502, level: 199_181_231 }, // ρ 5.0000: k 7.8400
    Calibration { attack: 673_747_728, level: 197_282_820 }, // ρ 5.5000: k 8.7653
    Calibration { attack: 664_327_766, level: 195_668_192 }, // ρ 6.0000: k 9.6977
    Calibration { attack: 656_179_194, level: 194_275_603 }, // ρ 6.5000: k 10.6363
    Calibration { attack: 649_048_730, level: 193_060_305 }, // ρ 7.0000: k 11.5803
    Calibration { attack: 642_747_511, level: 191_989_019 }, // ρ 7.5000: k 12.5291
    Calibration { attack: 637_131_625, level: 191_036_454 }, // ρ 8.0000: k 13.4822
    Calibration { attack: 627_532_495, level: 189_413_302 }, // ρ 9.0000: k 15.3995
    Calibration { attack: 619_606_163, level: 188_078_074 }, // ρ 10.0000: k 17.3294
    Calibration { attack: 612_930_798, level: 186_957_337 }, // ρ 11.0000: k 19.2700
    Calibration { attack: 607_218_067, level: 186_001_088 }, // ρ 12.0000: k 21.2196
    Calibration { attack: 602_263_677, level: 185_174_017 }, // ρ 13.0000: k 23.1770
    Calibration { attack: 597_918_514, level: 184_450_428 }, // ρ 14.0000: k 25.1412
    Calibration { attack: 594_070_984, level: 183_811_149 }, // ρ 15.0000: k 27.1115
    Calibration { attack: 590_635_781, level: 183_241_558 }, // ρ 16.0000: k 29.0871
    Calibration { attack: 584_750_526, level: 182_268_410 }, // ρ 18.0000: k 33.0523
    Calibration { attack: 579_877_883, level: 181_465_378 }, // ρ 20.0000: k 37.0334
    Calibration { attack: 575_765_073, level: 180_789_545 }, // ρ 22.0000: k 41.0277
    Calibration { attack: 572_238_650, level: 180_211_569 }, // ρ 24.0000: k 45.0333
    Calibration { attack: 569_175_317, level: 179_710_658 }, // ρ 26.0000: k 49.0487
    Calibration { attack: 566_484_821, level: 179_271_635 }, // ρ 28.0000: k 53.0725
    Calibration { attack: 564_099_450, level: 178_883_144 }, // ρ 30.0000: k 57.1039
    Calibration { attack: 561_967_325, level: 178_536_505 }, // ρ 32.0000: k 61.1419
    Calibration { attack: 558_309_303, level: 177_943_165 }, // ρ 36.0000: k 69.2353
    Calibration { attack: 555_275_700, level: 177_452_477 }, // ρ 40.0000: k 77.3484
    Calibration { attack: 552_711_662, level: 177_038_747 }, // ρ 44.0000: k 85.4779
    Calibration { attack: 550_510_665, level: 176_684_359 }, // ρ 48.0000: k 93.6215
    Calibration { attack: 548_596_824, level: 176_376_797 }, // ρ 52.0000: k 101.7771
    Calibration { attack: 546_914_484, level: 176_106_904 }, // ρ 56.0000: k 109.9432
    Calibration { attack: 545_421_826, level: 175_867_816 }, // ρ 60.0000: k 118.1187
    Calibration { attack: 544_086_762, level: 175_654_276 }, // ρ 64.0000: k 126.3024
    Calibration { attack: 541_794_332, level: 175_288_302 }, // ρ 72.0000: k 142.6914
    Calibration { attack: 539_891_419, level: 174_985_198 }, // ρ 80.0000: k 159.1049
    Calibration { attack: 538_281_806, level: 174_729_317 }, // ρ 88.0000: k 175.5387
    Calibration { attack: 536_899_204, level: 174_509_904 }, // ρ 96.0000: k 191.9899
    Calibration { attack: 535_696_324, level: 174_319_306 }, // ρ 104.0000: k 208.4561
    Calibration { attack: 534_638_449, level: 174_151_918 }, // ρ 112.0000: k 224.9353
    Calibration { attack: 533_699_466, level: 174_003_528 }, // ρ 120.0000: k 241.4262
    Calibration { attack: 532_859_320, level: 173_870_909 }, // ρ 128.0000: k 257.9273
    Calibration { attack: 531_416_067, level: 173_643_434 }, // ρ 144.0000: k 290.9562
    Calibration { attack: 530_217_442, level: 173_454_856 }, // ρ 160.0000: k 324.0155
    Calibration { attack: 529_203_153, level: 173_295_529 }, // ρ 176.0000: k 357.1002
    Calibration { attack: 528_331_622, level: 173_158_816 }, // ρ 192.0000: k 390.2065
    Calibration { attack: 527_573_169, level: 173_039_986 }, // ρ 208.0000: k 423.3314
    Calibration { attack: 526_905_989, level: 172_935_572 }, // ρ 224.0000: k 456.4726
    Calibration { attack: 526_313_671, level: 172_842_965 }, // ρ 240.0000: k 489.6282
    Calibration { attack: 525_783_609, level: 172_760_168 }, // ρ 256.0000: k 522.7966
    Calibration { attack: 524_872_842, level: 172_618_073 }, // ρ 288.0000: k 589.1668
    Calibration { attack: 524_116_269, level: 172_500_203 }, // ρ 320.0000: k 655.5747
    Calibration { attack: 523_475_931, level: 172_400_566 }, // ρ 352.0000: k 722.0143
    Calibration { attack: 522_925_638, level: 172_315_032 }, // ρ 384.0000: k 788.4809
    Calibration { attack: 522_446_685, level: 172_240_660 }, // ρ 416.0000: k 854.9707
    Calibration { attack: 522_025_328, level: 172_175_287 }, // ρ 448.0000: k 921.4808
    Calibration { attack: 521_651_220, level: 172_117_291 }, // ρ 480.0000: k 988.0090
    Calibration { attack: 521_316_410, level: 172_065_424 }, // ρ 512.0000: k 1054.5531
    Calibration { attack: 520_741_084, level: 171_976_381 }, // ρ 576.0000: k 1187.6829
    Calibration { attack: 520_263_122, level: 171_902_490 }, // ρ 640.0000: k 1320.8600
    Calibration { attack: 519_858_566, level: 171_840_009 }, // ρ 704.0000: k 1454.0767
    Calibration { attack: 519_510_884, level: 171_786_357 }, // ρ 768.0000: k 1587.3271
    Calibration { attack: 519_208_267, level: 171_739_695 }, // ρ 832.0000: k 1720.6067
    Calibration { attack: 518_942_034, level: 171_698_671 }, // ρ 896.0000: k 1853.9116
    Calibration { attack: 518_705_652, level: 171_662_269 }, // ρ 960.0000: k 1987.2391
    Calibration { attack: 518_494_098, level: 171_629_709 }, // ρ 1024.0000: k 2120.5866
    Calibration { attack: 518_130_567, level: 171_573_800 }, // ρ 1152.0000: k 2387.3337
    Calibration { attack: 517_828_558, level: 171_527_394 }, // ρ 1280.0000: k 2654.1401
    Calibration { attack: 517_572_933, level: 171_488_145 }, // ρ 1408.0000: k 2920.9960
    Calibration { attack: 517_353_248, level: 171_454_436 }, // ρ 1536.0000: k 3187.8942
    Calibration { attack: 517_162_039, level: 171_425_115 }, // ρ 1664.0000: k 3454.8290
    Calibration { attack: 516_993_823, level: 171_399_333 }, // ρ 1792.0000: k 3721.7956
    Calibration { attack: 516_844_470, level: 171_376_454 }, // ρ 1920.0000: k 3988.7905
    Calibration { attack: 516_710_807, level: 171_355_987 }, // ρ 2048.0000: k 4255.8105
    Calibration { attack: 516_481_129, level: 171_320_838 }, // ρ 2304.0000: k 4789.9159
    Calibration { attack: 516_290_327, level: 171_291_659 }, // ρ 2560.0000: k 5324.0956
    Calibration { attack: 516_128_836, level: 171_266_978 }, // ρ 2816.0000: k 5858.3376
    Calibration { attack: 515_990_055, level: 171_245_778 }, // ρ 3072.0000: k 6392.6327
    Calibration { attack: 515_869_267, level: 171_227_336 }, // ρ 3328.0000: k 6926.9736
    Calibration { attack: 515_763_008, level: 171_211_119 }, // ρ 3584.0000: k 7461.3546
    Calibration { attack: 515_668_667, level: 171_196_726 }, // ρ 3840.0000: k 7995.7711
    Calibration { attack: 515_584_240, level: 171_183_850 }, // ρ 4096.0000: k 8530.2191
    Calibration { attack: 515_439_172, level: 171_161_736 }, // ρ 4608.0000: k 9599.1973
    Calibration { attack: 515_318_665, level: 171_143_376 }, // ρ 5120.0000: k 10668.2690
    Calibration { attack: 515_216_675, level: 171_127_845 }, // ρ 5632.0000: k 11737.4189
    Calibration { attack: 515_129_032, level: 171_114_504 }, // ρ 6144.0000: k 12806.6355
    Calibration { attack: 515_052_756, level: 171_102_897 }, // ρ 6656.0000: k 13875.9098
    Calibration { attack: 514_985_656, level: 171_092_690 }, // ρ 7168.0000: k 14945.2345
    Calibration { attack: 514_926_085, level: 171_083_631 }, // ρ 7680.0000: k 16014.6037
    Calibration { attack: 514_872_776, level: 171_075_527 }, // ρ 8192.0000: k 17084.0127
];

/// Controller 105, release: 5 ms × 2^(v ÷ 14) for v of 0 to 126, in microseconds;
/// 127 is freeze.
#[rustfmt::skip]
pub const RELEASE_MICROSECONDS: [u32; 127] = [
    5000, 5254, 5520, 5801, 6095, 6404, 6730, 7071,
    7430, 7807, 8203, 8620, 9057, 9517, 10_000, 10_508,
    11_041, 11_601, 12_190, 12_809, 13_459, 14_142, 14_860, 15_614,
    16_407, 17_239, 18_114, 19_034, 20_000, 21_015, 22_082, 23_203,
    24_380, 25_618, 26_918, 28_284, 29_720, 31_228, 32_813, 34_479,
    36_229, 38_068, 40_000, 42_030, 44_164, 46_405, 48_761, 51_235,
    53_836, 56_569, 59_440, 62_457, 65_627, 68_958, 72_458, 76_136,
    80_000, 84_061, 88_327, 92_810, 97_521, 102_471, 107_672, 113_137,
    118_880, 124_913, 131_254, 137_916, 144_916, 152_271, 160_000, 168_121,
    176_654, 185_621, 195_042, 204_942, 215_344, 226_274, 237_759, 249_827,
    262_507, 275_831, 289_832, 304_542, 320_000, 336_242, 353_309, 371_241,
    390_084, 409_884, 430_688, 452_548, 475_518, 499_654, 525_015, 551_663,
    579_663, 609_085, 640_000, 672_484, 706_617, 742_483, 780_169, 819_767,
    861_376, 905_097, 951_036, 999_308, 1_050_029, 1_103_325, 1_159_326, 1_218_170,
    1_280_000, 1_344_968, 1_413_235, 1_484_966, 1_560_337, 1_639_535, 1_722_752, 1_810_193,
    1_902_073, 1_998_616, 2_100_059, 2_206_650, 2_318_653, 2_436_340, 2_560_000,
];

/// Controller 106, attack: 1 ms × 100^(v ÷ 127) for v of 1 to 127, in
/// microseconds; 0 is auto, written 0.
#[rustfmt::skip]
pub const ATTACK_MICROSECONDS: [u32; 128] = [
    0, 1037, 1075, 1115, 1156, 1199, 1243, 1289,
    1337, 1386, 1437, 1490, 1545, 1602, 1661, 1723,
    1786, 1852, 1921, 1992, 2065, 2141, 2221, 2303,
    2388, 2476, 2567, 2662, 2760, 2862, 2968, 3077,
    3191, 3309, 3431, 3558, 3689, 3825, 3967, 4113,
    4265, 4423, 4586, 4755, 4931, 5113, 5302, 5497,
    5700, 5911, 6129, 6355, 6590, 6834, 7086, 7348,
    7619, 7900, 8192, 8494, 8808, 9133, 9471, 9820,
    10_183, 10_559, 10_949, 11_353, 11_772, 12_207, 12_658, 13_125,
    13_610, 14_113, 14_634, 15_174, 15_734, 16_315, 16_918, 17_543,
    18_190, 18_862, 19_559, 20_281, 21_030, 21_806, 22_612, 23_447,
    24_312, 25_210, 26_141, 27_106, 28_107, 29_145, 30_221, 31_337,
    32_495, 33_695, 34_939, 36_229, 37_567, 38_954, 40_392, 41_884,
    43_431, 45_034, 46_697, 48_422, 50_210, 52_064, 53_986, 55_980,
    58_047, 60_190, 62_413, 64_718, 67_108, 69_586, 72_155, 74_820,
    77_583, 80_447, 83_418, 86_498, 89_692, 93_004, 96_439, 100_000,
];

/// Controller 108, sensitivity: 2^((v − 32) ÷ 16) in Q24, −12 dB to +35.6 dB.
#[rustfmt::skip]
pub const SENSITIVITY_Q24: [i32; 128] = [
    4_194_304, 4_380_002, 4_573_921, 4_776_426, 4_987_896, 5_208_729, 5_439_339, 5_680_159,
    5_931_642, 6_194_258, 6_468_501, 6_754_886, 7_053_950, 7_366_255, 7_692_387, 8_032_959,
    8_388_608, 8_760_003, 9_147_842, 9_552_851, 9_975_792, 10_417_458, 10_878_679, 11_360_319,
    11_863_283, 12_388_516, 12_937_002, 13_509_772, 14_107_901, 14_732_511, 15_384_775, 16_065_917,
    16_777_216, 17_520_007, 18_295_684, 19_105_703, 19_951_585, 20_834_917, 21_757_357, 22_720_638,
    23_726_566, 24_777_031, 25_874_004, 27_019_544, 28_215_802, 29_465_022, 30_769_550, 32_131_834,
    33_554_432, 35_040_014, 36_591_368, 38_211_406, 39_903_169, 41_669_834, 43_514_715, 45_441_276,
    47_453_133, 49_554_062, 51_748_008, 54_039_088, 56_431_603, 58_930_044, 61_539_100, 64_263_668,
    67_108_864, 70_080_027, 73_182_735, 76_422_812, 79_806_339, 83_339_667, 87_029_429, 90_882_551,
    94_906_266, 99_108_125, 103_496_017, 108_078_177, 112_863_206, 117_860_087, 123_078_199, 128_527_337,
    134_217_728, 140_160_054, 146_365_470, 152_845_623, 159_612_677, 166_679_334, 174_058_859, 181_765_103,
    189_812_531, 198_216_250, 206_992_033, 216_156_353, 225_726_413, 235_720_175, 246_156_398, 257_054_673,
    268_435_456, 280_320_109, 292_730_940, 305_691_246, 319_225_354, 333_358_668, 348_117_717, 363_530_205,
    379_625_062, 396_432_500, 413_984_066, 432_312_707, 451_452_825, 471_440_350, 492_312_797, 514_109_347,
    536_870_912, 560_640_218, 585_461_881, 611_382_493, 638_450_708, 666_717_336, 696_235_434, 727_060_411,
    759_250_125, 792_865_000, 827_968_132, 864_625_413, 902_905_651, 942_880_699, 984_625_594, 1_028_218_693,
];

/// Controller 111, the gate's threshold as a level in Q28: 0 off, otherwise
/// −96 + v ÷ 2 dB of a full-scale sine's level.
#[rustfmt::skip]
pub const GATE_Q28: [i32; 128] = [
    0, 4507, 4774, 5056, 5356, 5673, 6010, 6366,
    6743, 7142, 7566, 8014, 8489, 8992, 9524, 10_089,
    10_687, 11_320, 11_991, 12_701, 13_454, 14_251, 15_095, 15_990,
    16_937, 17_941, 19_004, 20_130, 21_323, 22_586, 23_924, 25_342,
    26_844, 28_434, 30_119, 31_904, 33_794, 35_796, 37_918, 40_164,
    42_544, 45_065, 47_735, 50_564, 53_560, 56_734, 60_095, 63_656,
    67_428, 71_423, 75_655, 80_138, 84_887, 89_917, 95_244, 100_888,
    106_866, 113_198, 119_906, 127_011, 134_536, 142_508, 150_952, 159_897,
    169_371, 179_407, 190_038, 201_298, 213_226, 225_860, 239_243, 253_419,
    268_435, 284_341, 301_190, 319_036, 337_940, 357_964, 379_175, 401_643,
    425_442, 450_651, 477_353, 505_638, 535_599, 567_335, 600_952, 636_561,
    674_279, 714_233, 756_554, 801_383, 848_867, 899_166, 952_445, 1_008_881,
    1_068_661, 1_131_983, 1_199_057, 1_270_106, 1_345_364, 1_425_082, 1_509_524, 1_598_968,
    1_693_713, 1_794_072, 1_900_377, 2_012_982, 2_132_259, 2_258_603, 2_392_434, 2_534_194,
    2_684_355, 2_843_413, 3_011_895, 3_190_361, 3_379_402, 3_579_644, 3_791_752, 4_016_427,
    4_254_415, 4_506_505, 4_773_532, 5_056_382, 5_355_991, 5_673_354, 6_009_521, 6_365_608,
];
