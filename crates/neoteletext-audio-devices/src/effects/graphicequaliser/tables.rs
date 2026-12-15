//! The coefficients of `graphicequaliser`'s ten band-shelving sections,
//! written by `examples/graphicequaliser_tables.rs`: do not edit.
//!
//! Source: `neoteletext-common/docs/audio/graphicequaliser.md` GEQ-3 and
//! GEQ-4 (DEC-8301 item 2): Zavalishin, "The Art of VA Filter Design"
//! 2.1.2, equations 3.13, 4.14, 4.20 and 10.19, at 48000 Hz, with
//! R = sinh(ln 2 / 2) = 0.353553.

use super::{Band, Section};

/// Each band, lowest first: its integrator gain g in Q30, and for each
/// whole decibel from -12 to +12 its section's feedback 2RM + g in Q29,
/// the loop's solution 1 / (1 + 2RM g + g²) in Q31 and the mix
/// (M⁻² - 1) 2RM in Q30.
#[rustfmt::skip]
pub const BANDS: [Band; 10] = [
    // 31.62 Hz (x = -5): g = 0.002070.
    Band {
        gain: 2_222_333,
        sections: [
            Section { feedback: 758_562_747, solution: 2_141_221_943, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 716_191_570, solution: 2_141_570_742, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 676_190_599, solution: 2_141_900_132, mix: -923_201_143 }, // -10 dB
            Section { feedback: 638_427_247, solution: 2_142_211_191, mix: -822_375_604 }, // -9 dB
            Section { feedback: 602_776_344, solution: 2_142_504_931, mix: -724_275_912 }, // -8 dB
            Section { feedback: 569_119_721, solution: 2_142_782_314, mix: -628_576_906 }, // -7 dB
            Section { feedback: 537_345_820, solution: 2_143_044_247, mix: -534_961_382 }, // -6 dB
            Section { feedback: 507_349_324, solution: 2_143_291_586, mix: -443_119_042 }, // -5 dB
            Section { feedback: 479_030_805, solution: 2_143_525_141, mix: -352_745_465 }, // -4 dB
            Section { feedback: 452_296_399, solution: 2_143_745_678, mix: -263_541_098 }, // -3 dB
            Section { feedback: 427_057_492, solution: 2_143_953_921, mix: -175_210_265 }, // -2 dB
            Section { feedback: 403_230_428, solution: 2_144_150_551, mix: -87_460_185 }, // -1 dB
            Section { feedback: 380_736_229, solution: 2_144_336_215, mix: 0 }, // +0 dB
            Section { feedback: 359_500_336, solution: 2_144_511_523, mix: 87_460_185 }, // +1 dB
            Section { feedback: 339_452_360, solution: 2_144_677_051, mix: 175_210_265 }, // +2 dB
            Section { feedback: 320_525_850, solution: 2_144_833_342, mix: 263_541_098 }, // +3 dB
            Section { feedback: 302_658_072, solution: 2_144_980_912, mix: 352_745_465 }, // +4 dB
            Section { feedback: 285_789_803, solution: 2_145_120_245, mix: 443_119_042 }, // +5 dB
            Section { feedback: 269_865_129, solution: 2_145_251_801, mix: 534_961_382 }, // +6 dB
            Section { feedback: 254_831_268, solution: 2_145_376_012, mix: 628_576_906 }, // +7 dB
            Section { feedback: 240_638_388, solution: 2_145_493_289, mix: 724_275_912 }, // +8 dB
            Section { feedback: 227_239_445, solution: 2_145_604_017, mix: 822_375_604 }, // +9 dB
            Section { feedback: 214_590_027, solution: 2_145_708_561, mix: 923_201_143 }, // +10 dB
            Section { feedback: 202_648_207, solution: 2_145_807_267, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 191_374_401, solution: 2_145_900_459, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 63.10 Hz (x = -4): g = 0.004130.
    Band {
        gain: 4_434_156,
        sections: [
            Section { feedback: 759_668_659, solution: 2_135_007_948, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 717_297_481, solution: 2_135_699_972, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 677_296_510, solution: 2_136_353_698, mix: -923_201_143 }, // -10 dB
            Section { feedback: 639_533_158, solution: 2_136_971_222, mix: -822_375_604 }, // -9 dB
            Section { feedback: 603_882_255, solution: 2_137_554_529, mix: -724_275_912 }, // -8 dB
            Section { feedback: 570_225_632, solution: 2_138_105_500, mix: -628_576_906 }, // -7 dB
            Section { feedback: 538_451_732, solution: 2_138_625_910, mix: -534_961_382 }, // -6 dB
            Section { feedback: 508_455_235, solution: 2_139_117_441, mix: -443_119_042 }, // -5 dB
            Section { feedback: 480_136_716, solution: 2_139_581_685, mix: -352_745_465 }, // -4 dB
            Section { feedback: 453_402_310, solution: 2_140_020_143, mix: -263_541_098 }, // -3 dB
            Section { feedback: 428_163_404, solution: 2_140_434_240, mix: -175_210_265 }, // -2 dB
            Section { feedback: 404_336_340, solution: 2_140_825_319, mix: -87_460_185 }, // -1 dB
            Section { feedback: 381_842_141, solution: 2_141_194_653, mix: 0 }, // +0 dB
            Section { feedback: 360_606_247, solution: 2_141_543_444, mix: 87_460_185 }, // +1 dB
            Section { feedback: 340_558_271, solution: 2_141_872_828, mix: 175_210_265 }, // +2 dB
            Section { feedback: 321_631_761, solution: 2_142_183_879, mix: 263_541_098 }, // +3 dB
            Section { feedback: 303_763_984, solution: 2_142_477_614, mix: 352_745_465 }, // +4 dB
            Section { feedback: 286_895_714, solution: 2_142_754_991, mix: 443_119_042 }, // +5 dB
            Section { feedback: 270_971_041, solution: 2_143_016_918, mix: 534_961_382 }, // +6 dB
            Section { feedback: 255_937_180, solution: 2_143_264_252, mix: 628_576_906 }, // +7 dB
            Section { feedback: 241_744_299, solution: 2_143_497_802, mix: 724_275_912 }, // +8 dB
            Section { feedback: 228_345_356, solution: 2_143_718_335, mix: 822_375_604 }, // +9 dB
            Section { feedback: 215_695_939, solution: 2_143_926_572, mix: 923_201_143 }, // +10 dB
            Section { feedback: 203_754_118, solution: 2_144_123_199, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 192_480_313, solution: 2_144_308_859, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 125.89 Hz (x = -3): g = 0.008240.
    Band {
        gain: 8_847_454,
        sections: [
            Section { feedback: 761_875_308, solution: 2_122_662_976, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 719_504_131, solution: 2_124_028_284, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 679_503_159, solution: 2_125_318_830, mix: -923_201_143 }, // -10 dB
            Section { feedback: 641_739_808, solution: 2_126_538_625, mix: -822_375_604 }, // -9 dB
            Section { feedback: 606_088_904, solution: 2_127_691_471, mix: -724_275_912 }, // -8 dB
            Section { feedback: 572_432_282, solution: 2_128_780_975, mix: -628_576_906 }, // -7 dB
            Section { feedback: 540_658_381, solution: 2_129_810_557, mix: -534_961_382 }, // -6 dB
            Section { feedback: 510_661_884, solution: 2_130_783_460, mix: -443_119_042 }, // -5 dB
            Section { feedback: 482_343_365, solution: 2_131_702_756, mix: -352_745_465 }, // -4 dB
            Section { feedback: 455_608_960, solution: 2_132_571_355, mix: -263_541_098 }, // -3 dB
            Section { feedback: 430_370_053, solution: 2_133_392_016, mix: -175_210_265 }, // -2 dB
            Section { feedback: 406_542_989, solution: 2_134_167_349, mix: -87_460_185 }, // -1 dB
            Section { feedback: 384_048_790, solution: 2_134_899_828, mix: 0 }, // +0 dB
            Section { feedback: 362_812_896, solution: 2_135_591_795, mix: 87_460_185 }, // +1 dB
            Section { feedback: 342_764_920, solution: 2_136_245_465, mix: 175_210_265 }, // +2 dB
            Section { feedback: 323_838_410, solution: 2_136_862_936, mix: 263_541_098 }, // +3 dB
            Section { feedback: 305_970_633, solution: 2_137_446_195, mix: 352_745_465 }, // +4 dB
            Section { feedback: 289_102_363, solution: 2_137_997_119, mix: 443_119_042 }, // +5 dB
            Section { feedback: 273_177_690, solution: 2_138_517_485, mix: 534_961_382 }, // +6 dB
            Section { feedback: 258_143_829, solution: 2_139_008_975, mix: 628_576_906 }, // +7 dB
            Section { feedback: 243_950_949, solution: 2_139_473_179, mix: 724_275_912 }, // +8 dB
            Section { feedback: 230_552_006, solution: 2_139_911_601, mix: 822_375_604 }, // +9 dB
            Section { feedback: 217_902_588, solution: 2_140_325_662, mix: 923_201_143 }, // +10 dB
            Section { feedback: 205_960_768, solution: 2_140_716_709, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 194_686_962, solution: 2_141_086_011, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 251.19 Hz (x = -2): g = 0.016442.
    Band {
        gain: 17_654_183,
        sections: [
            Section { feedback: 766_278_673, solution: 2_098_243_371, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 723_907_495, solution: 2_100_907_046, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 683_906_524, solution: 2_103_427_931, mix: -923_201_143 }, // -10 dB
            Section { feedback: 646_143_172, solution: 2_105_813_358, mix: -822_375_604 }, // -9 dB
            Section { feedback: 610_492_269, solution: 2_108_070_316, mix: -724_275_912 }, // -8 dB
            Section { feedback: 576_835_646, solution: 2_110_205_466, mix: -628_576_906 }, // -7 dB
            Section { feedback: 545_061_745, solution: 2_112_225_150, mix: -534_961_382 }, // -6 dB
            Section { feedback: 515_065_249, solution: 2_114_135_406, mix: -443_119_042 }, // -5 dB
            Section { feedback: 486_746_730, solution: 2_115_941_978, mix: -352_745_465 }, // -4 dB
            Section { feedback: 460_012_324, solution: 2_117_650_327, mix: -263_541_098 }, // -3 dB
            Section { feedback: 434_773_418, solution: 2_119_265_645, mix: -175_210_265 }, // -2 dB
            Section { feedback: 410_946_353, solution: 2_120_792_867, mix: -87_460_185 }, // -1 dB
            Section { feedback: 388_452_154, solution: 2_122_236_679, mix: 0 }, // +0 dB
            Section { feedback: 367_216_261, solution: 2_123_601_531, mix: 87_460_185 }, // +1 dB
            Section { feedback: 347_168_285, solution: 2_124_891_646, mix: 175_210_265 }, // +2 dB
            Section { feedback: 328_241_775, solution: 2_126_111_032, mix: 263_541_098 }, // +3 dB
            Section { feedback: 310_373_997, solution: 2_127_263_492, mix: 352_745_465 }, // +4 dB
            Section { feedback: 293_505_728, solution: 2_128_352_631, mix: 443_119_042 }, // +5 dB
            Section { feedback: 277_581_054, solution: 2_129_381_869, mix: 534_961_382 }, // +6 dB
            Section { feedback: 262_547_193, solution: 2_130_354_446, mix: 628_576_906 }, // +7 dB
            Section { feedback: 248_354_313, solution: 2_131_273_433, mix: 724_275_912 }, // +8 dB
            Section { feedback: 234_955_370, solution: 2_132_141_741, mix: 822_375_604 }, // +9 dB
            Section { feedback: 222_305_952, solution: 2_132_962_126, mix: 923_201_143 }, // +10 dB
            Section { feedback: 210_364_132, solution: 2_133_737_199, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 199_090_327, solution: 2_134_469_433, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 501.19 Hz (x = -1): g = 0.032814.
    Band {
        gain: 35_234_192,
        sections: [
            Section { feedback: 775_068_677, solution: 2_050_351_482, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 732_697_499, solution: 2_055_433_862, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 692_696_528, solution: 2_060_255_113, mix: -923_201_143 }, // -10 dB
            Section { feedback: 654_933_176, solution: 2_064_827_468, mix: -822_375_604 }, // -9 dB
            Section { feedback: 619_282_273, solution: 2_069_162_713, mix: -724_275_912 }, // -8 dB
            Section { feedback: 585_625_650, solution: 2_073_272_187, mix: -628_576_906 }, // -7 dB
            Section { feedback: 553_851_750, solution: 2_077_166_788, mix: -534_961_382 }, // -6 dB
            Section { feedback: 523_855_253, solution: 2_080_856_979, mix: -443_119_042 }, // -5 dB
            Section { feedback: 495_536_734, solution: 2_084_352_796, mix: -352_745_465 }, // -4 dB
            Section { feedback: 468_802_328, solution: 2_087_663_856, mix: -263_541_098 }, // -3 dB
            Section { feedback: 443_563_422, solution: 2_090_799_366, mix: -175_210_265 }, // -2 dB
            Section { feedback: 419_736_357, solution: 2_093_768_133, mix: -87_460_185 }, // -1 dB
            Section { feedback: 397_242_158, solution: 2_096_578_577, mix: 0 }, // +0 dB
            Section { feedback: 376_006_265, solution: 2_099_238_740, mix: 87_460_185 }, // +1 dB
            Section { feedback: 355_958_289, solution: 2_101_756_298, mix: 175_210_265 }, // +2 dB
            Section { feedback: 337_031_779, solution: 2_104_138_573, mix: 263_541_098 }, // +3 dB
            Section { feedback: 319_164_002, solution: 2_106_392_547, mix: 352_745_465 }, // +4 dB
            Section { feedback: 302_295_732, solution: 2_108_524_871, mix: 443_119_042 }, // +5 dB
            Section { feedback: 286_371_059, solution: 2_110_541_881, mix: 534_961_382 }, // +6 dB
            Section { feedback: 271_337_197, solution: 2_112_449_605, mix: 628_576_906 }, // +7 dB
            Section { feedback: 257_144_317, solution: 2_114_253_780, mix: 724_275_912 }, // +8 dB
            Section { feedback: 243_745_374, solution: 2_115_959_862, mix: 822_375_604 }, // +9 dB
            Section { feedback: 231_095_957, solution: 2_117_573_035, mix: 923_201_143 }, // +10 dB
            Section { feedback: 219_154_136, solution: 2_119_098_228, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 207_880_331, solution: 2_120_540_120, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 1000.00 Hz (x = 0): g = 0.065543.
    Band {
        gain: 70_376_757,
        sections: [
            Section { feedback: 792_639_960, solution: 1_958_009_380, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 750_268_782, solution: 1_967_287_989, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 710_267_811, solution: 1_976_128_621, mix: -923_201_143 }, // -10 dB
            Section { feedback: 672_504_459, solution: 1_984_547_940, mix: -822_375_604 }, // -9 dB
            Section { feedback: 636_853_556, solution: 1_992_562_390, mix: -724_275_912 }, // -8 dB
            Section { feedback: 603_196_933, solution: 2_000_188_147, mix: -628_576_906 }, // -7 dB
            Section { feedback: 571_423_032, solution: 2_007_441_083, mix: -534_961_382 }, // -6 dB
            Section { feedback: 541_426_536, solution: 2_014_336_730, mix: -443_119_042 }, // -5 dB
            Section { feedback: 513_108_017, solution: 2_020_890_256, mix: -352_745_465 }, // -4 dB
            Section { feedback: 486_373_611, solution: 2_027_116_435, mix: -263_541_098 }, // -3 dB
            Section { feedback: 461_134_704, solution: 2_033_029_635, mix: -175_210_265 }, // -2 dB
            Section { feedback: 437_307_640, solution: 2_038_643_801, mix: -87_460_185 }, // -1 dB
            Section { feedback: 414_813_441, solution: 2_043_972_443, mix: 0 }, // +0 dB
            Section { feedback: 393_577_548, solution: 2_049_028_631, mix: 87_460_185 }, // +1 dB
            Section { feedback: 373_529_572, solution: 2_053_824_990, mix: 175_210_265 }, // +2 dB
            Section { feedback: 354_603_062, solution: 2_058_373_695, mix: 263_541_098 }, // +3 dB
            Section { feedback: 336_735_284, solution: 2_062_686_479, mix: 352_745_465 }, // +4 dB
            Section { feedback: 319_867_015, solution: 2_066_774_626, mix: 443_119_042 }, // +5 dB
            Section { feedback: 303_942_341, solution: 2_070_648_984, mix: 534_961_382 }, // +6 dB
            Section { feedback: 288_908_480, solution: 2_074_319_967, mix: 628_576_906 }, // +7 dB
            Section { feedback: 274_715_600, solution: 2_077_797_564, mix: 724_275_912 }, // +8 dB
            Section { feedback: 261_316_657, solution: 2_081_091_343, mix: 822_375_604 }, // +9 dB
            Section { feedback: 248_667_239, solution: 2_084_210_469, mix: 923_201_143 }, // +10 dB
            Section { feedback: 236_725_419, solution: 2_087_163_706, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 225_451_614, solution: 2_089_959_432, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 1995.26 Hz (x = 1): g = 0.131337.
    Band {
        gain: 141_022_089,
        sections: [
            Section { feedback: 827_962_626, solution: 1_785_777_784, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 785_591_448, solution: 1_801_304_248, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 745_590_477, solution: 1_816_211_984, mix: -923_201_143 }, // -10 dB
            Section { feedback: 707_827_125, solution: 1_830_514_013, mix: -822_375_604 }, // -9 dB
            Section { feedback: 672_176_222, solution: 1_844_224_247, mix: -724_275_912 }, // -8 dB
            Section { feedback: 638_519_599, solution: 1_857_357_347, mix: -628_576_906 }, // -7 dB
            Section { feedback: 606_745_698, solution: 1_869_928_600, mix: -534_961_382 }, // -6 dB
            Section { feedback: 576_749_202, solution: 1_881_953_793, mix: -443_119_042 }, // -5 dB
            Section { feedback: 548_430_683, solution: 1_893_449_102, mix: -352_745_465 }, // -4 dB
            Section { feedback: 521_696_277, solution: 1_904_430_989, mix: -263_541_098 }, // -3 dB
            Section { feedback: 496_457_370, solution: 1_914_916_100, mix: -175_210_265 }, // -2 dB
            Section { feedback: 472_630_306, solution: 1_924_921_185, mix: -87_460_185 }, // -1 dB
            Section { feedback: 450_136_107, solution: 1_934_463_010, mix: 0 }, // +0 dB
            Section { feedback: 428_900_214, solution: 1_943_558_290, mix: 87_460_185 }, // +1 dB
            Section { feedback: 408_852_238, solution: 1_952_223_622, mix: 175_210_265 }, // +2 dB
            Section { feedback: 389_925_728, solution: 1_960_475_428, mix: 263_541_098 }, // +3 dB
            Section { feedback: 372_057_950, solution: 1_968_329_907, mix: 352_745_465 }, // +4 dB
            Section { feedback: 355_189_681, solution: 1_975_802_987, mix: 443_119_042 }, // +5 dB
            Section { feedback: 339_265_007, solution: 1_982_910_289, mix: 534_961_382 }, // +6 dB
            Section { feedback: 324_231_146, solution: 1_989_667_096, mix: 628_576_906 }, // +7 dB
            Section { feedback: 310_038_266, solution: 1_996_088_327, mix: 724_275_912 }, // +8 dB
            Section { feedback: 296_639_323, solution: 2_002_188_509, mix: 822_375_604 }, // +9 dB
            Section { feedback: 283_989_905, solution: 2_007_981_766, mix: 923_201_143 }, // +10 dB
            Section { feedback: 272_048_085, solution: 2_013_481_802, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 260_774_280, solution: 2_018_701_891, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 3981.07 Hz (x = 2): g = 0.266622.
    Band {
        gain: 286_283_013,
        sections: [
            Section { feedback: 900_593_087, solution: 1_483_833_056, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 858_221_910, solution: 1_505_725_659, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 818_220_939, solution: 1_526_994_798, mix: -923_201_143 }, // -10 dB
            Section { feedback: 780_457_587, solution: 1_547_633_009, mix: -822_375_604 }, // -9 dB
            Section { feedback: 744_806_684, solution: 1_567_635_290, mix: -724_275_912 }, // -8 dB
            Section { feedback: 711_150_061, solution: 1_586_998_983, mix: -628_576_906 }, // -7 dB
            Section { feedback: 679_376_160, solution: 1_605_723_643, mix: -534_961_382 }, // -6 dB
            Section { feedback: 649_379_663, solution: 1_623_810_902, mix: -443_119_042 }, // -5 dB
            Section { feedback: 621_061_145, solution: 1_641_264_320, mix: -352_745_465 }, // -4 dB
            Section { feedback: 594_326_739, solution: 1_658_089_237, mix: -263_541_098 }, // -3 dB
            Section { feedback: 569_087_832, solution: 1_674_292_623, mix: -175_210_265 }, // -2 dB
            Section { feedback: 545_260_768, solution: 1_689_882_923, mix: -87_460_185 }, // -1 dB
            Section { feedback: 522_766_569, solution: 1_704_869_912, mix: 0 }, // +0 dB
            Section { feedback: 501_530_676, solution: 1_719_264_540, mix: 87_460_185 }, // +1 dB
            Section { feedback: 481_482_700, solution: 1_733_078_797, mix: 175_210_265 }, // +2 dB
            Section { feedback: 462_556_190, solution: 1_746_325_568, mix: 263_541_098 }, // +3 dB
            Section { feedback: 444_688_412, solution: 1_759_018_505, mix: 352_745_465 }, // +4 dB
            Section { feedback: 427_820_143, solution: 1_771_171_900, mix: 443_119_042 }, // +5 dB
            Section { feedback: 411_895_469, solution: 1_782_800_568, mix: 534_961_382 }, // +6 dB
            Section { feedback: 396_861_608, solution: 1_793_919_736, mix: 628_576_906 }, // +7 dB
            Section { feedback: 382_668_728, solution: 1_804_544_938, mix: 724_275_912 }, // +8 dB
            Section { feedback: 369_269_785, solution: 1_814_691_926, mix: 822_375_604 }, // +9 dB
            Section { feedback: 356_620_367, solution: 1_824_376_575, mix: 923_201_143 }, // +10 dB
            Section { feedback: 344_678_547, solution: 1_833_614_812, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 333_404_741, solution: 1_842_422_539, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 7943.28 Hz (x = 3): g = 0.572411.
    Band {
        gain: 614_621_935,
        sections: [
            Section { feedback: 1_064_762_549, solution: 1_005_729_907, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 1_022_391_371, solution: 1_027_468_369, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 982_390_400, solution: 1_048_871_118, mix: -923_201_143 }, // -10 dB
            Section { feedback: 944_627_048, solution: 1_069_911_270, mix: -822_375_604 }, // -9 dB
            Section { feedback: 908_976_145, solution: 1_090_564_021, mix: -724_275_912 }, // -8 dB
            Section { feedback: 875_319_522, solution: 1_110_806_731, mix: -628_576_906 }, // -7 dB
            Section { feedback: 843_545_621, solution: 1_130_618_979, mix: -534_961_382 }, // -6 dB
            Section { feedback: 813_549_125, solution: 1_149_982_598, mix: -443_119_042 }, // -5 dB
            Section { feedback: 785_230_606, solution: 1_168_881_684, mix: -352_745_465 }, // -4 dB
            Section { feedback: 758_496_200, solution: 1_187_302_588, mix: -263_541_098 }, // -3 dB
            Section { feedback: 733_257_293, solution: 1_205_233_886, mix: -175_210_265 }, // -2 dB
            Section { feedback: 709_430_229, solution: 1_222_666_330, mix: -87_460_185 }, // -1 dB
            Section { feedback: 686_936_030, solution: 1_239_592_783, mix: 0 }, // +0 dB
            Section { feedback: 665_700_137, solution: 1_256_008_145, mix: 87_460_185 }, // +1 dB
            Section { feedback: 645_652_161, solution: 1_271_909_260, mix: 175_210_265 }, // +2 dB
            Section { feedback: 626_725_651, solution: 1_287_294_814, mix: 263_541_098 }, // +3 dB
            Section { feedback: 608_857_873, solution: 1_302_165_229, mix: 352_745_465 }, // +4 dB
            Section { feedback: 591_989_604, solution: 1_316_522_549, mix: 443_119_042 }, // +5 dB
            Section { feedback: 576_064_930, solution: 1_330_370_318, mix: 534_961_382 }, // +6 dB
            Section { feedback: 561_031_069, solution: 1_343_713_463, mix: 628_576_906 }, // +7 dB
            Section { feedback: 546_838_189, solution: 1_356_558_166, mix: 724_275_912 }, // +8 dB
            Section { feedback: 533_439_246, solution: 1_368_911_747, mix: 822_375_604 }, // +9 dB
            Section { feedback: 520_789_828, solution: 1_380_782_539, mix: 923_201_143 }, // +10 dB
            Section { feedback: 508_848_008, solution: 1_392_179_777, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 497_574_202, solution: 1_403_113_475, mix: 1_134_376_692 }, // +12 dB
        ],
    },
    // 15848.93 Hz (x = 4): g = 1.693166.
    Band {
        gain: 1_818_023_076,
        sections: [
            Section { feedback: 1_666_463_119, solution: 343_287_771, mix: -1_134_376_692 }, // -12 dB
            Section { feedback: 1_624_091_941, solution: 350_780_924, mix: -1_027_086_726 }, // -11 dB
            Section { feedback: 1_584_090_970, solution: 358_161_412, mix: -923_201_143 }, // -10 dB
            Section { feedback: 1_546_327_618, solution: 365_419_817, mix: -822_375_604 }, // -9 dB
            Section { feedback: 1_510_676_715, solution: 372_547_428, mix: -724_275_912 }, // -8 dB
            Section { feedback: 1_477_020_092, solution: 379_536_269, mix: -628_576_906 }, // -7 dB
            Section { feedback: 1_445_246_192, solution: 386_379_123, mix: -534_961_382 }, // -6 dB
            Section { feedback: 1_415_249_695, solution: 393_069_543, mix: -443_119_042 }, // -5 dB
            Section { feedback: 1_386_931_176, solution: 399_601_859, mix: -352_745_465 }, // -4 dB
            Section { feedback: 1_360_196_770, solution: 405_971_178, mix: -263_541_098 }, // -3 dB
            Section { feedback: 1_334_957_864, solution: 412_173_374, mix: -175_210_265 }, // -2 dB
            Section { feedback: 1_311_130_800, solution: 418_205_071, mix: -87_460_185 }, // -1 dB
            Section { feedback: 1_288_636_600, solution: 424_063_628, mix: 0 }, // +0 dB
            Section { feedback: 1_267_400_707, solution: 429_747_107, mix: 87_460_185 }, // +1 dB
            Section { feedback: 1_247_352_731, solution: 435_254_250, mix: 175_210_265 }, // +2 dB
            Section { feedback: 1_228_426_221, solution: 440_584_437, mix: 263_541_098 }, // +3 dB
            Section { feedback: 1_210_558_444, solution: 445_737_658, mix: 352_745_465 }, // +4 dB
            Section { feedback: 1_193_690_174, solution: 450_714_469, mix: 443_119_042 }, // +5 dB
            Section { feedback: 1_177_765_501, solution: 455_515_953, mix: 534_961_382 }, // +6 dB
            Section { feedback: 1_162_731_639, solution: 460_143_676, mix: 628_576_906 }, // +7 dB
            Section { feedback: 1_148_538_759, solution: 464_599_650, mix: 724_275_912 }, // +8 dB
            Section { feedback: 1_135_139_816, solution: 468_886_287, mix: 822_375_604 }, // +9 dB
            Section { feedback: 1_122_490_399, solution: 473_006_359, mix: 923_201_143 }, // +10 dB
            Section { feedback: 1_110_548_578, solution: 476_962_957, mix: 1_027_086_726 }, // +11 dB
            Section { feedback: 1_099_274_773, solution: 480_759_452, mix: 1_134_376_692 }, // +12 dB
        ],
    },
];

/// Samples in which the slowest section, the lowest band at +12 dB, rings
/// down from a state at `analog::LIMIT` to below one unit: 596 ms.
pub const RING_SAMPLES: u32 = 28_631;
