mod single {
    type F = f32;
    include!("loops.rs");
}
mod double {
    type F = f64;
    include!("loops.rs");
}
fn main() {
    let cases: &[(&str, usize, usize, usize, usize, usize)] = &[
        ("increment_f32", 0, 4000, 4000, 5050, 1),
        ("increment_f64", 0, 4000, 4000, 1799, 1),
        ("odd_neighbor_f32", 1, 4000, 2000, 1896, 1),
        ("odd_neighbor_f64", 1, 4000, 2000, 1675, 1),
        ("even_polynomial_f32", 2, 4000, 2000, 1298, 1),
        ("even_polynomial_f64", 2, 4000, 2000, 1059, 1),
        ("shift_backward_f32", 3, 4000, 3999, 503, 1),
        ("shift_backward_f64", 3, 4000, 3999, 655, 1),
        ("reverse_increment_f32", 4, 4000, 4000, 1890, 1),
        ("reverse_increment_f64", 4, 4000, 4000, 1356, 1),
        ("head_bias_f32", 5, 4000, 3999, 1658, 1),
        ("head_bias_f64", 5, 4000, 3999, 1202, 1),
        ("middle_bias_f32", 6, 4000, 4000, 720, 1),
        ("middle_bias_f64", 6, 4000, 4000, 934, 1),
        ("mirror_lower_f32", 7, 64, 2016, 772, 1),
        ("mirror_lower_f64", 7, 64, 2016, 766, 1),
        ("triangular_update_f32", 8, 64, 2016, 919, 1),
        ("triangular_update_f64", 8, 64, 2016, 1033, 1),
        ("transpose_scale_f32", 9, 64, 4096, 338, 1),
        ("transpose_scale_f64", 9, 64, 4096, 338, 1),
        ("adjacent_five_f32", 10, 4000, 3995, 1149, 1),
        ("adjacent_five_f64", 10, 4000, 3995, 1183, 1),
        ("triangular_convolution_f32", 11, 64, 2016, 441, 1),
        ("triangular_convolution_f64", 11, 64, 2016, 507, 1),
        ("diagonal_prefix_f32", 12, 64, 4032, 726, 1),
        ("diagonal_prefix_f64", 12, 64, 4032, 575, 1),
        ("row_prefix_f32", 13, 64, 4032, 780, 1),
        ("row_prefix_f64", 13, 64, 4032, 631, 1),
        ("lookahead_add_f32", 14, 4000, 3999, 1536, 1),
        ("lookahead_add_f64", 14, 4000, 3999, 1177, 1),
        ("reverse_accumulate_f32", 15, 4000, 4000, 1605, 1),
        ("reverse_accumulate_f64", 15, 4000, 4000, 1221, 1),
        ("expand_positive_f32", 16, 4000, 2000, 534, 1),
        ("expand_positive_f64", 16, 4000, 2000, 585, 1),
        ("choose_addend_f32", 17, 4000, 4000, 212, 1),
        ("choose_addend_f64", 17, 4000, 4000, 220, 1),
        ("flatten_mix_f32", 18, 64, 4096, 527, 1),
        ("flatten_mix_f64", 18, 64, 4096, 504, 1),
        ("column_weighted_scan_f32", 19, 64, 4096, 216, 1),
        ("column_weighted_scan_f64", 19, 64, 4096, 245, 1),
        ("paired_mix_f32", 20, 4000, 2000, 1471, 1),
        ("paired_mix_f64", 20, 4000, 2000, 1011, 1),
        ("decimate_update_f32", 21, 4000, 2000, 1342, 3),
        ("decimate_update_f64", 21, 4000, 2000, 1067, 3),
        ("shifted_row_f32", 22, 64, 63, 24520, 1),
        ("shifted_row_f64", 22, 64, 63, 44066, 1),
        ("packed_triangle_f32", 23, 64, 2080, 1406, 1),
        ("packed_triangle_f64", 23, 64, 2080, 1438, 1),
        ("product_accumulate_f32", 24, 4000, 4000, 1413, 3),
        ("product_accumulate_f64", 24, 4000, 4000, 1173, 3),
        ("branch_carry_f32", 25, 4000, 3999, 335, 5),
        ("branch_carry_f64", 25, 4000, 3999, 328, 5),
        ("split_store_f32", 26, 4000, 3999, 309, 3),
        ("split_store_f64", 26, 4000, 3999, 322, 3),
        ("lookahead_mix_f32", 27, 4000, 3999, 1825, 1),
        ("lookahead_mix_f64", 27, 4000, 3999, 1423, 1),
        ("strided_add_f32", 28, 4000, 4000, 2345, 1),
        ("strided_add_f64", 28, 4000, 4000, 2176, 1),
        ("stepped_add_f32", 29, 4000, 4000, 2208, 1),
        ("stepped_add_f64", 29, 4000, 4000, 1749, 1),
        ("half_shift_f32", 30, 4000, 2000, 9723, 1),
        ("half_shift_f64", 30, 4000, 2000, 5485, 1),
        ("stepped_lookahead_f32", 31, 4000, 3999, 1950, 1),
        ("stepped_lookahead_f64", 31, 4000, 3999, 1547, 1),
        ("sliding_convolution_f32", 32, 4000, 4000000, 2, 1),
        ("sliding_convolution_f64", 32, 4000, 4000000, 1, 1),
        ("opposite_neighbors_f32", 33, 4000, 3998, 474, 3),
        ("opposite_neighbors_f64", 33, 4000, 3998, 524, 3),
        ("scale_lookahead_f32", 34, 4000, 3999, 603, 3),
        ("scale_lookahead_f64", 34, 4000, 3999, 729, 3),
        ("crossing_neighbors_f32", 35, 4000, 3998, 584, 3),
        ("crossing_neighbors_f64", 35, 4000, 3998, 728, 3),
        ("update_scan_f32", 36, 4000, 3999, 187, 3),
        ("update_scan_f64", 36, 4000, 3999, 212, 3),
        ("lag_four_f32", 37, 4000, 3996, 919, 1),
        ("lag_four_f64", 37, 4000, 3996, 1072, 1),
        ("square_carry_f32", 38, 4000, 3999, 229, 9),
        ("square_carry_f64", 38, 4000, 3999, 247, 9),
        ("column_prefix_f32", 39, 64, 4096, 253, 1),
        ("column_prefix_f64", 39, 64, 4096, 287, 1),
        ("triangular_square_f32", 40, 64, 2016, 455, 1),
        ("triangular_square_f64", 40, 64, 2016, 474, 1),
        ("lower_sum_f32", 41, 64, 2080, 1359, 1),
        ("lower_sum_f64", 41, 64, 2080, 1177, 1),
        ("orthogonal_scans_f32", 42, 64, 4032, 189, 3),
        ("orthogonal_scans_f64", 42, 64, 4032, 201, 3),
        ("transposed_scans_f32", 43, 64, 4032, 193, 3),
        ("transposed_scans_f64", 43, 64, 4032, 206, 3),
        ("weighted_columns_f32", 44, 64, 4096, 255, 3),
        ("weighted_columns_f64", 44, 64, 4096, 289, 3),
        ("product_neighbors_f32", 45, 4000, 3999, 480, 3),
        ("product_neighbors_f64", 45, 4000, 3999, 608, 3),
        ("biased_prefix_f32", 46, 4000, 3999, 119, 1),
        ("biased_prefix_f64", 46, 4000, 3999, 129, 1),
    ];
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["list"] {
        for (name, _, _, _, rounds, _) in cases {
            println!("{name}\t{rounds}");
        }
        return;
    }
    if args.len() != 2 {
        std::process::exit(2)
    }
    let rounds: usize = args[0].parse().unwrap();
    if rounds == 0 {
        std::process::exit(2)
    }
    for &(name, id, dim, units, _, mask) in cases {
        if name == args[1] {
            let run = if name.ends_with("_f32") {
                single::bench
            } else {
                double::bench
            };
            let (ns, h) = run(id, dim, rounds, mask);
            println!("{name}\t{}\t{h:016x}", ns * 1000 / (units * rounds) as u64);
            return;
        }
    }
    std::process::exit(2)
}
