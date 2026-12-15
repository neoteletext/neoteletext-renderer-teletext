//! The octave band meter's filters, written by `examples/spectrum_tables.rs`:
//! do not edit. Each band's two state-variable band-pass sections, in Q31,
//! and the gain between them, in Q30, at each rate.

use super::{Band, Rate, Section};

/// The bands at 8000 hertz: the lowest 7 are metered.
#[rustfmt::skip]
const BANDS_8000: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.497 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_137_348_452, gain: 20_590_124, square: 198_355 }, Section { solution: 2_130_476_939, gain: 34_108_108, square: 546_058 }], between: 533_120_399 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_126_962_081, gain: 40_887_467, square: 785_997 }, Section { solution: 2_112_745_293, gain: 67_501_625, square: 2_156_658 }], between: 533_304_554 },
    // 125.9 Hz: sections at 97.7 and 162.2 Hz, Q 2.070, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_105_364_055, gain: 80_787_507, square: 3_099_997 }, Section { solution: 2_075_095_302, gain: 132_388_074, square: 8_446_167 }], between: 534_038_528 },
    // 251.2 Hz: sections at 194.9 and 323.4 Hz, Q 2.065, 0.500 between; -13.3 and -13.5 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_058_910_619, gain: 157_905_926, square: 12_110_424 }, Section { solution: 1_991_838_463, gain: 254_352_805, square: 32_480_219 }], between: 536_973_916 },
    // 501.2 Hz: sections at 389.3 and 643.1 Hz, Q 2.044, 0.511 between; -13.3 and -14.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_953_826_129, gain: 301_043_612, square: 46_384_504 }, Section { solution: 1_800_335_473, gain: 464_566_131, square: 119_878_597 }], between: 548_875_641 },
    // 1000.0 Hz: sections at 779.9 and 1266.0 Hz, Q 1.961, 0.559 between; -13.4 and -17.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_702_737_271, gain: 538_404_522, square: 170_243_192 }, Section { solution: 1_366_890_226, gain: 741_687_930, square: 402_447_083 }], between: 599_918_056 },
    // 1995.3 Hz: sections at 1582.5 and 2408.5 Hz, Q 1.647, 0.821 between; -13.8 and -86.9 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_102_566_704, gain: 789_563_682, square: 565_417_770 }, Section { solution: 570_691_330, gain: 791_019_126, square: 1_096_409_259 }], between: 881_547_119 },
    // 3981.1 Hz: not metered.
    Band::ABSENT,
    // 7943.3 Hz: not metered.
    Band::ABSENT,
    // 15848.9 Hz: not metered.
    Band::ABSENT,
];

/// The bands at 11025 hertz: the lowest 8 are metered.
#[rustfmt::skip]
const BANDS_11025: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_159_494, gain: 14_960_073, square: 104_573 }, Section { solution: 2_135_225_336, gain: 24_804_027, square: 288_138 }], between: 533_091_159 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_132_711_872, gain: 29_747_085, square: 414_913 }, Section { solution: 2_122_596_221, gain: 49_202_968, square: 1_140_552 }], between: 533_188_104 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_117_387_050, gain: 58_940_074, square: 1_640_669 }, Section { solution: 2_096_169_156, gain: 96_990_937, square: 4_487_826 }], between: 533_574_283 },
    // 251.2 Hz: sections at 194.9 and 323.6 Hz, Q 2.068, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_085_005_718, gain: 115_906_808, square: 6_443_334 }, Section { solution: 2_038_895_237, gain: 188_547_537, square: 17_435_998 }], between: 535_115_390 },
    // 501.2 Hz: sections at 389.1 and 644.5 Hz, Q 2.057, 0.504 between; -13.3 and -13.7 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_013_584_645, gain: 224_148_077, square: 24_951_700 }, Section { solution: 1_909_247_064, gain: 354_628_009, square: 65_869_435 }], between: 541_309_823 },
    // 1000.0 Hz: sections at 777.9 and 1276.7 Hz, Q 2.014, 0.528 between; -13.3 and -15.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_846_959_028, gain: 416_235_971, square: 93_804_129 }, Section { solution: 1_609_746_426, gain: 612_890_068, square: 233_349_942 }], between: 566_942_028 },
    // 1995.3 Hz: sections at 1565.4 and 2479.7 Hz, Q 1.843, 0.640 between; -13.5 and -23.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_443_023_337, gain: 690_084_530, square: 330_013_137 }, Section { solution: 979_733_779, gain: 836_344_268, square: 713_940_613 }], between: 686_849_138 },
    // 3981.1 Hz: sections at 3247.2 and 4525.8 Hz, Q 1.228, 1.654 between; -15.2 dB at the neighbours' centres.
    Band { sections: [Section { solution: 558_647_940, gain: 741_784_337, square: 984_956_648 }, Section { solution: 135_845_003, gain: 470_374_650, square: 1_628_711_442 }], between: 1_775_902_459 },
    // 7943.3 Hz: not metered.
    Band::ABSENT,
    // 15848.9 Hz: not metered.
    Band::ABSENT,
];

/// The bands at 16000 hertz: the lowest 8 are metered.
#[rustfmt::skip]
const BANDS_16000: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_142_453_992, gain: 10_319_374, square: 49_704 }, Section { solution: 2_139_083_769, gain: 17_122_094, square: 137_052 }], between: 533_074_082 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_137_372_819, gain: 20_541_580, square: 197_418 }, Section { solution: 2_130_518_197, gain: 34_027_960, square: 543_484 }], between: 533_120_107 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_127_012_104, gain: 40_791_543, square: 782_295 }, Section { solution: 2_112_831_347, gain: 67_344_383, square: 2_146_535 }], between: 533_303_390 },
    // 251.2 Hz: sections at 194.9 and 323.7 Hz, Q 2.070, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_105_469_336, gain: 80_599_945, square: 3_085_465 }, Section { solution: 2_075_280_943, gain: 132_085_622, square: 8_406_867 }], between: 534_033_885 },
    // 501.2 Hz: sections at 388.9 and 645.3 Hz, Q 2.065, 0.500 between; -13.3 and -13.5 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_059_141_473, gain: 157_547_827, square: 12_054_207 }, Section { solution: 1_992_257_046, gain: 253_798_534, square: 32_332_021 }], between: 536_955_299 },
    // 1000.0 Hz: sections at 776.7 and 1283.1 Hz, Q 2.044, 0.511 between; -13.3 and -14.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_954_361_549, gain: 300_399_678, square: 46_173_630 }, Section { solution: 1_801_306_749, gain: 463_678_219, square: 119_356_401 }], between: 548_799_328 },
    // 1995.3 Hz: sections at 1556.0 and 2526.2 Hz, Q 1.962, 0.558 between; -13.4 and -17.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_704_038_310, gain: 537_441_774, square: 169_505_379 }, Section { solution: 1_368_995_596, gain: 740_817_309, square: 400_885_355 }], between: 599_575_898 },
    // 3981.1 Hz: sections at 3157.2 and 4806.9 Hz, Q 1.649, 0.819 between; -13.8 and -80.0 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_105_546_302, gain: 789_122_120, square: 563_263_356 }, Section { solution: 573_804_500, gain: 792_027_534, square: 1_093_242_760 }], between: 879_244_693 },
    // 7943.3 Hz: not metered.
    Band::ABSENT,
    // 15848.9 Hz: not metered.
    Band::ABSENT,
];

/// The bands at 22050 hertz: the lowest 9 are metered.
#[rustfmt::skip]
const BANDS_22050: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_143_841_589, gain: 7_492_799, square: 26_188 }, Section { solution: 2_141_409_274, gain: 12_437_604, square: 72_239 }], between: 533_066_772 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_177_033, gain: 14_924_756, square: 104_079 }, Section { solution: 2_135_254_890, gain: 24_745_609, square: 286_778 }], between: 533_091_005 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_132_747_611, gain: 29_677_106, square: 412_956 }, Section { solution: 2_122_657_188, gain: 49_087_791, square: 1_135_186 }], between: 533_187_491 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_117_461_275, gain: 58_802_432, square: 1_632_958 }, Section { solution: 2_096_298_408, gain: 96_766_893, square: 4_466_841 }], between: 533_571_841 },
    // 501.2 Hz: sections at 388.9 and 645.7 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_085_165_051, gain: 115_640_420, square: 6_413_261 }, Section { solution: 2_039_180_609, gain: 188_125_249, square: 17_355_554 }], between: 535_105_632 },
    // 1000.0 Hz: sections at 776.3 and 1285.9 Hz, Q 2.057, 0.504 between; -13.3 and -13.7 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_013_944_262, gain: 223_651_939, square: 24_836_929 }, Section { solution: 1_909_903_979, gain: 353_894_764, square: 65_574_765 }], between: 541_270_379 },
    // 1995.3 Hz: sections at 1552.1 and 2547.4 Hz, Q 2.014, 0.528 between; -13.3 and -15.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_847_818_096, gain: 415_404_475, square: 93_386_291 }, Section { solution: 1_611_246_927, gain: 611_902_203, square: 232_381_704 }], between: 566_775_004 },
    // 3981.1 Hz: sections at 3123.3 and 4948.5 Hz, Q 1.844, 0.639 between; -13.5 and -23.2 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_445_098_796, gain: 689_158_011, square: 328_654_875 }, Section { solution: 982_565_412, gain: 836_115_309, square: 711_493_404 }], between: 685_988_263 },
    // 7943.3 Hz: sections at 6477.3 and 9034.9 Hz, Q 1.232, 1.642 between; -15.2 dB at the neighbours' centres.
    Band { sections: [Section { solution: 562_514_476, gain: 743_128_592, square: 981_734_920 }, Section { solution: 137_982_221, gain: 473_535_794, square: 1_625_108_989 }], between: 1_762_704_218 },
    // 15848.9 Hz: not metered.
    Band::ABSENT,
];

/// The bands at 24000 hertz: the lowest 9 are metered.
#[rustfmt::skip]
const BANDS_24000: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_144_139_003, gain: 6_884_959, square: 22_108 }, Section { solution: 2_141_906_928, gain: 11_429_689, square: 60_991 }], between: 533_065_505 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_776_635, gain: 13_715_921, square: 87_878 }, Section { solution: 2_136_264_692, gain: 22_745_656, square: 242_182 }], between: 533_085_960 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_133_968_403, gain: 27_281_127, square: 348_768 }, Section { solution: 2_124_737_702, gain: 45_142_634, square: 959_110 }], between: 533_167_401 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_119_992_842, gain: 54_086_790, square: 1_379_901 }, Section { solution: 2_100_699_992, gain: 89_083_564, square: 3_777_732 }], between: 533_491_791 },
    // 501.2 Hz: sections at 388.8 and 645.8 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_090_585_605, gain: 106_500_933, square: 5_425_489 }, Section { solution: 2_048_871_549, gain: 173_601_687, square: 14_709_339 }], between: 534_785_821 },
    // 1000.0 Hz: sections at 776.2 and 1286.4 Hz, Q 2.060, 0.503 between; -13.3 and -13.6 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_026_135_404, gain: 206_569_564, square: 21_060_283 }, Section { solution: 1_932_167_878, gain: 328_477_173, square: 55_842_587 }], between: 539_979_135 },
    // 1995.3 Hz: sections at 1551.4 and 2551.2 Hz, Q 2.023, 0.523 between; -13.3 and -14.8 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_876_850_623, gain: 386_471_808, square: 79_580_365 }, Section { solution: 1_662_290_087, gain: 576_722_147, square: 200_090_488 }], between: 561_334_704 },
    // 3981.1 Hz: sections at 3117.6 and 4975.1 Hz, Q 1.879, 0.613 between; -13.5 and -21.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_515_434_789, gain: 655_230_513, square: 283_302_870 }, Section { solution: 1_081_016_197, gain: 823_904_467, square: 627_944_866 }], between: 658_554_519 },
    // 7943.3 Hz: sections at 6420.7 and 9191.4 Hz, Q 1.351, 1.303 between; -14.6 dB at the neighbours' centres.
    Band { sections: [Section { solution: 698_649_708, gain: 780_172_719, square: 871_208_369 }, Section { solution: 222_232_734, gain: 576_990_066, square: 1_498_058_053 }], between: 1_399_406_665 },
    // 15848.9 Hz: not metered.
    Band::ABSENT,
];

/// The bands at 32000 hertz: the lowest 9 are metered.
#[rustfmt::skip]
const BANDS_32000: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_144_978_340, gain: 5_165_731, square: 12_441 }, Section { solution: 2_143_309_836, gain: 8_577_854, square: 34_330 }], between: 533_062_503 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_142_465_997, gain: 10_294_986, square: 49_470 }, Section { solution: 2_139_103_913, gain: 17_081_694, square: 136_405 }], between: 533_074_009 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_137_397_126, gain: 20_493_149, square: 196_486 }, Section { solution: 2_130_559_353, gain: 33_947_998, square: 540_922 }], between: 533_119_816 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_127_062_002, gain: 40_695_841, square: 778_610 }, Section { solution: 2_112_917_180, gain: 67_187_500, square: 2_136_459 }], between: 533_302_232 },
    // 501.2 Hz: sections at 388.8 and 645.9 Hz, Q 2.070, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_105_574_341, gain: 80_412_809, square: 3_071_001 }, Section { solution: 2_075_466_080, gain: 131_783_831, square: 8_367_748 }], between: 534_029_265 },
    // 1000.0 Hz: sections at 776.0 and 1287.6 Hz, Q 2.065, 0.500 between; -13.3 and -13.5 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_059_371_685, gain: 157_190_498, square: 11_998_248 }, Section { solution: 1_992_674_431, gain: 253_245_331, square: 32_184_484 }], between: 536_936_770 },
    // 1995.3 Hz: sections at 1549.8 and 2560.2 Hz, Q 2.044, 0.511 between; -13.3 and -14.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_954_895_372, gain: 299_756_917, square: 45_963_692 }, Section { solution: 1_802_275_245, gain: 462_791_336, square: 118_836_355 }], between: 548_723_391 },
    // 3981.1 Hz: sections at 3104.5 and 5040.8 Hz, Q 1.962, 0.558 between; -13.4 and -17.0 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_705_335_373, gain: 536_479_674, square: 168_770_580 }, Section { solution: 1_371_096_144, gain: 739_944_655, square: 399_328_738 }], between: 599_235_620 },
    // 7943.3 Hz: sections at 6298.8 and 9593.7 Hz, Q 1.650, 0.817 between; -13.8 and -75.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_108_518_793, gain: 788_674_297, square: 561_115_564 }, Section { solution: 576_918_271, gain: 793_024_195, square: 1_090_080_529 }], between: 876_961_458 },
    // 15848.9 Hz: not metered.
    Band::ABSENT,
];

/// The bands at 44100 hertz: the lowest 10 are metered.
#[rustfmt::skip]
const BANDS_44100: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_145_667_636, gain: 3_749_577, square: 6552 }, Section { solution: 2_144_460_256, gain: 6_227_621, square: 18_085 }], between: 533_060_676 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_143_850_263, gain: 7_475_080, square: 26_064 }, Section { solution: 2_141_423_794, gain: 12_408_225, square: 71_898 }], between: 533_066_734 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_194_529, gain: 14_889_522, square: 103_588 }, Section { solution: 2_135_284_371, gain: 24_687_327, square: 285_425 }], between: 533_090_852 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_132_783_261, gain: 29_607_290, square: 411_008 }, Section { solution: 2_122_718_001, gain: 48_972_881, square: 1_129_845 }], between: 533_186_882 },
    // 501.2 Hz: sections at 388.8 and 646.0 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_117_535_310, gain: 58_665_106, square: 1_625_283 }, Section { solution: 2_096_427_319, gain: 96_543_351, square: 4_445_954 }], between: 533_569_411 },
    // 1000.0 Hz: sections at 775.9 and 1288.3 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_085_323_955, gain: 115_374_624, square: 6_383_327 }, Section { solution: 2_039_465_184, gain: 187_703_839, square: 17_275_476 }], between: 535_095_921 },
    // 1995.3 Hz: sections at 1548.8 and 2565.8 Hz, Q 2.058, 0.504 between; -13.3 and -13.7 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_014_302_840, gain: 223_156_802, square: 24_722_677 }, Section { solution: 1_910_558_990, gain: 353_162_713, square: 65_281_367 }], between: 541_231_124 },
    // 3981.1 Hz: sections at 3096.7 and 5083.0 Hz, Q 2.014, 0.528 between; -13.3 and -15.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_848_674_537, gain: 414_574_150, square: 92_970_246 }, Section { solution: 1_612_743_418, gain: 610_914_404, square: 231_417_102 }], between: 566_608_835 },
    // 7943.3 Hz: sections at 6231.4 and 9875.2 Hz, Q 1.845, 0.638 between; -13.5 and -23.2 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_447_168_281, gain: 688_229_992, square: 327_301_619 }, Section { solution: 985_393_071, gain: 835_879_800, square: 709_052_114 }], between: 685_132_918 },
    // 15848.9 Hz: sections at 12920.4 and 18036.4 Hz, Q 1.235, 1.630 between; -15.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 566_378_780, gain: 744_454_969, square: 978_520_420 }, Section { solution: 140_132_641, gain: 476_682_720, square: 1_621_509_544 }], between: 1_749_713_534 },
];

/// The bands at 48000 hertz: the lowest 10 are metered.
#[rustfmt::skip]
const BANDS_48000: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_145_815_562, gain: 3_445_161, square: 5531 }, Section { solution: 2_144_706_939, gain: 5_722_283, square: 15_268 }], between: 533_060_359 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_144_146_966, gain: 6_868_675, square: 22_003 }, Section { solution: 2_141_920_248, gain: 11_402_684, square: 60_703 }], between: 533_065_473 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_792_682, gain: 13_683_531, square: 87_462 }, Section { solution: 2_136_291_701, gain: 22_692_059, square: 241_039 }], between: 533_085_830 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_134_001_047, gain: 27_216_911, square: 347_123 }, Section { solution: 2_124_793_279, gain: 45_036_851, square: 954_595 }], between: 533_166_887 },
    // 501.2 Hz: sections at 388.8 and 646.0 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_120_060_432, gain: 53_960_322, square: 1_373_412 }, Section { solution: 2_100_817_325, gain: 88_877_306, square: 3_760_049 }], between: 533_489_740 },
    // 1000.0 Hz: sections at 775.8 and 1288.4 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_090_729_956, gain: 106_255_476, square: 5_400_136 }, Section { solution: 2_049_129_139, gain: 173_210_698, square: 14_641_315 }], between: 534_777_631 },
    // 1995.3 Hz: sections at 1548.7 and 2566.8 Hz, Q 2.060, 0.503 between; -13.3 and -13.6 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_026_458_885, gain: 206_109_189, square: 20_963_168 }, Section { solution: 1_932_758_387, gain: 327_787_628, square: 55_591_392 }], between: 539_946_106 },
    // 3981.1 Hz: sections at 3095.4 and 5090.5 Hz, Q 2.023, 0.523 between; -13.3 and -14.8 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_877_618_439, gain: 385_684_061, square: 79_223_868 }, Section { solution: 1_663_648_515, gain: 575_742_973, square: 199_248_800 }], between: 561_196_235 },
    // 7943.3 Hz: sections at 6220.2 and 9928.0 Hz, Q 1.880, 0.613 between; -13.5 and -21.0 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_517_299_348, gain: 654_262_636, square: 282_119_410 }, Section { solution: 1_083_692_060, gain: 823_457_927, square: 625_715_536 }], between: 657_871_347 },
    // 15848.9 Hz: sections at 12808.2 and 18347.4 Hz, Q 1.354, 1.296 between; -14.6 dB at the neighbours' centres.
    Band { sections: [Section { solution: 702_388_002, gain: 780_923_796, square: 868_240_878 }, Section { solution: 224_788_148, gain: 579_616_686, square: 1_494_542_777 }], between: 1_391_596_285 },
];

/// The bands at 88200 hertz: the lowest 10 are metered.
#[rustfmt::skip]
const BANDS_88200: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_146_576_898, gain: 1_875_581, square: 1639 }, Section { solution: 2_145_975_413, gain: 3_116_006, square: 4525 }], between: 533_059_152 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_145_671_950, gain: 3_740_702, square: 6521 }, Section { solution: 2_144_467_450, gain: 6_212_890, square: 18_000 }], between: 533_060_666 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_143_858_917, gain: 7_457_402, square: 25_941 }, Section { solution: 2_141_438_278, gain: 12_378_915, square: 71_558 }], between: 533_066_696 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_211_983, gain: 14_854_371, square: 103_098 }, Section { solution: 2_135_313_779, gain: 24_629_182, square: 284_078 }], between: 533_090_699 },
    // 501.2 Hz: sections at 388.8 and 646.1 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_132_818_824, gain: 29_537_637, square: 409_070 }, Section { solution: 2_122_778_660, gain: 48_858_236, square: 1_124_529 }], between: 533_186_275 },
    // 1000.0 Hz: sections at 775.8 and 1288.9 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_117_609_157, gain: 58_528_095, square: 1_617_644 }, Section { solution: 2_096_555_890, gain: 96_320_310, square: 4_425_163 }], between: 533_566_993 },
    // 1995.3 Hz: sections at 1548.0 and 2570.5 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_085_482_430, gain: 115_109_417, square: 6_353_531 }, Section { solution: 2_039_748_963, gain: 187_283_306, square: 17_195_762 }], between: 535_086_256 },
    // 3981.1 Hz: sections at 3090.3 and 5119.6 Hz, Q 2.058, 0.504 between; -13.3 and -13.7 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_014_660_380, gain: 222_662_663, square: 24_608_943 }, Section { solution: 1_911_212_102, gain: 352_431_855, square: 64_989_235 }], between: 541_192_059 },
    // 7943.3 Hz: sections at 6178.7 and 10142.4 Hz, Q 2.014, 0.528 between; -13.3 and -15.1 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_849_528_359, gain: 413_744_997, square: 92_555_987 }, Section { solution: 1_614_235_908, gain: 609_926_680, square: 230_456_127 }], between: 566_443_517 },
    // 15848.9 Hz: sections at 12432.6 and 19706.8 Hz, Q 1.846, 0.637 between; -13.5 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_449_231_803, gain: 687_300_494, square: 325_953_355 }, Section { solution: 988_216_737, gain: 835_637_777, square: 706_616_745 }], between: 684_283_061 },
];

/// The bands at 96000 hertz: the lowest 10 are metered.
#[rustfmt::skip]
const BANDS_96000: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_146_650_665, gain: 1_723_249, square: 1383 }, Section { solution: 2_146_098_216, gain: 2_862_994, square: 3819 }], between: 533_059_073 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_145_819_523, gain: 3_437_006, square: 5505 }, Section { solution: 2_144_713_544, gain: 5_708_746, square: 15_195 }], between: 533_060_351 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_144_154_910, gain: 6_852_429, square: 21_899 }, Section { solution: 2_141_933_536, gain: 11_375_743, square: 60_416 }], between: 533_065_440 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_808_690, gain: 13_651_218, square: 87_049 }, Section { solution: 2_136_318_645, gain: 22_638_587, square: 239_901 }], between: 533_085_702 },
    // 501.2 Hz: sections at 388.8 and 646.1 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_134_033_610, gain: 27_152_844, square: 345_485 }, Section { solution: 2_124_848_718, gain: 44_931_313, square: 950_102 }], between: 533_166_374 },
    // 1000.0 Hz: sections at 775.8 and 1288.9 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_120_127_850, gain: 53_834_146, square: 1_366_953 }, Section { solution: 2_100_934_350, gain: 88_671_514, square: 3_742_448 }], between: 533_487_699 },
    // 1995.3 Hz: sections at 1548.0 and 2570.8 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_090_873_921, gain: 106_010_568, square: 5_374_901 }, Section { solution: 2_049_386_014, gain: 172_820_534, square: 14_573_602 }], between: 534_769_479 },
    // 3981.1 Hz: sections at 3090.0 and 5121.5 Hz, Q 2.060, 0.503 between; -13.3 and -13.6 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_026_781_439, gain: 205_649_760, square: 20_866_495 }, Section { solution: 1_933_347_186, gain: 327_099_265, square: 55_341_291 }], between: 539_913_235 },
    // 7943.3 Hz: sections at 6176.1 and 10157.2 Hz, Q 2.023, 0.523 between; -13.3 and -14.8 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_878_383_916, gain: 384_897_521, square: 78_868_915 }, Section { solution: 1_665_003_227, gain: 574_764_201, square: 198_410_358 }], between: 561_058_467 },
    // 15848.9 Hz: sections at 12410.4 and 19811.6 Hz, Q 1.881, 0.612 between; -13.5 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_519_158_414, gain: 653_293_998, square: 280_940_450 }, Section { solution: 1_086_363_444, gain: 823_006_106, square: 623_492_124 }], between: 657_192_360 },
];

/// The bands at 176400 hertz: the lowest 10 are metered.
#[rustfmt::skip]
const BANDS_176400: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_147_030_587, gain: 937_989, square: 410 }, Section { solution: 2_146_730_397, gain: 1_558_550, square: 1132 }], between: 533_058_771 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_146_579_049, gain: 1_871_140, square: 1631 }, Section { solution: 2_145_978_994, gain: 3_108_630, square: 4503 }], between: 533_059_149 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_145_676_253, gain: 3_731_849, square: 6491 }, Section { solution: 2_144_474_628, gain: 6_198_193, square: 17_915 }], between: 533_060_657 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_143_867_551, gain: 7_439_767, square: 25_818 }, Section { solution: 2_141_452_727, gain: 12_349_674, square: 71_220 }], between: 533_066_657 },
    // 501.2 Hz: sections at 388.8 and 646.1 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_229_395, gain: 14_819_302, square: 102_611 }, Section { solution: 2_135_343_116, gain: 24_571_173, square: 282_738 }], between: 533_090_548 },
    // 1000.0 Hz: sections at 775.7 and 1289.1 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_132_854_299, gain: 29_468_147, square: 407_141 }, Section { solution: 2_122_839_167, gain: 48_743_856, square: 1_119_239 }], between: 533_185_671 },
    // 1995.3 Hz: sections at 1547.8 and 2571.7 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_117_682_815, gain: 58_391_400, square: 1_610_041 }, Section { solution: 2_096_684_122, gain: 96_097_770, square: 4_404_470 }], between: 533_564_586 },
    // 3981.1 Hz: sections at 3088.7 and 5128.9 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_085_640_479, gain: 114_844_799, square: 6_323_874 }, Section { solution: 2_040_031_950, gain: 186_863_648, square: 17_116_410 }], between: 535_076_637 },
    // 7943.3 Hz: sections at 6166.0 and 10215.0 Hz, Q 2.058, 0.504 between; -13.3 and -13.7 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_015_016_887, gain: 222_169_522, square: 24_495_723 }, Section { solution: 1_911_863_321, gain: 351_702_191, square: 64_698_365 }], between: 541_153_183 },
    // 15848.9 Hz: sections at 12328.0 and 20237.6 Hz, Q 2.015, 0.527 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_850_379_569, gain: 412_917_017, square: 92_143_507 }, Section { solution: 1_615_724_405, gain: 608_939_043, square: 229_498_767 }], between: 566_279_046 },
];

/// The bands at 192000 hertz: the lowest 10 are metered.
#[rustfmt::skip]
const BANDS_192000: [Band; 10] = [
    // 31.6 Hz: sections at 24.5 and 40.8 Hz, Q 2.072, 0.496 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_147_067_422, gain: 861_792, square: 346 }, Section { solution: 2_146_791_664, gain: 1_431_959, square: 955 }], between: 533_058_751 },
    // 63.1 Hz: sections at 48.9 and 81.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_146_652_641, gain: 1_719_169, square: 1377 }, Section { solution: 2_146_101_504, gain: 2_856_216, square: 3801 }], between: 533_059_071 },
    // 125.9 Hz: sections at 97.7 and 162.3 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_145_823_475, gain: 3_428_871, square: 5479 }, Section { solution: 2_144_720_133, gain: 5_695_240, square: 15_124 }], between: 533_060_343 },
    // 251.2 Hz: sections at 194.9 and 323.8 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_144_162_835, gain: 6_836_222, square: 21_796 }, Section { solution: 2_141_946_793, gain: 11_348_866, square: 60_131 }], between: 533_065_408 },
    // 501.2 Hz: sections at 388.8 and 646.1 Hz, Q 2.072, 0.496 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_140_824_659, gain: 13_618_981, square: 86_638 }, Section { solution: 2_136_345_523, gain: 22_585_241, square: 238_769 }], between: 533_085_574 },
    // 1000.0 Hz: sections at 775.7 and 1289.1 Hz, Q 2.072, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_134_066_093, gain: 27_088_928, square: 343_855 }, Section { solution: 2_124_904_016, gain: 44_826_020, square: 945_630 }], between: 533_165_865 },
    // 1995.3 Hz: sections at 1547.8 and 2571.8 Hz, Q 2.071, 0.497 between; -13.3 and -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_120_195_096, gain: 53_708_261, square: 1_360_524 }, Section { solution: 2_101_051_069, gain: 88_466_185, square: 3_724_929 }], between: 533_485_668 },
    // 3981.1 Hz: sections at 3088.7 and 5129.4 Hz, Q 2.069, 0.498 between; -13.3 and -13.4 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_091_017_500, gain: 105_766_207, square: 5_349_783 }, Section { solution: 2_049_642_176, gain: 172_431_194, square: 14_506_199 }], between: 534_761_366 },
    // 7943.3 Hz: sections at 6165.3 and 10218.8 Hz, Q 2.060, 0.503 between; -13.3 and -13.6 dB at the neighbours' centres.
    Band { sections: [Section { solution: 2_027_103_070, gain: 205_191_274, square: 20_770_261 }, Section { solution: 1_933_934_281, gain: 326_412_085, square: 55_092_280 }], between: 539_880_523 },
    // 15848.9 Hz: sections at 12322.7 and 20267.1 Hz, Q 2.024, 0.522 between; -13.3 dB at the neighbours' centres.
    Band { sections: [Section { solution: 1_879_147_063, gain: 384_112_189, square: 78_515_502 }, Section { solution: 1_666_354_229, gain: 573_785_840, square: 197_575_152 }], between: 560_921_396 },
];

/// Each rate's bands.
#[rustfmt::skip]
pub const RATES: [Rate; 12] = [
    Rate { hertz: 8000, bands: &BANDS_8000, present: 7 },
    Rate { hertz: 11_025, bands: &BANDS_11025, present: 8 },
    Rate { hertz: 16_000, bands: &BANDS_16000, present: 8 },
    Rate { hertz: 22_050, bands: &BANDS_22050, present: 9 },
    Rate { hertz: 24_000, bands: &BANDS_24000, present: 9 },
    Rate { hertz: 32_000, bands: &BANDS_32000, present: 9 },
    Rate { hertz: 44_100, bands: &BANDS_44100, present: 10 },
    Rate { hertz: 48_000, bands: &BANDS_48000, present: 10 },
    Rate { hertz: 88_200, bands: &BANDS_88200, present: 10 },
    Rate { hertz: 96_000, bands: &BANDS_96000, present: 10 },
    Rate { hertz: 176_400, bands: &BANDS_176400, present: 10 },
    Rate { hertz: 192_000, bands: &BANDS_192000, present: 10 },
];

/// The most any section's state or a band's output reaches for an input of
/// one, whatever the input does, rounded up: the largest sum of the magnitudes
/// of their impulse responses over every band at every rate (6.40).
pub const STATE_GAIN_BOUND: i32 = 7;
