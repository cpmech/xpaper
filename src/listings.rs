//! The Rust identifiers the code listings highlight.
//!
//! `assets/listings-rust.tex` receives these lists as literal comma-separated
//! text, because `listings` does not expand macros inside `\lstset` values.

/// Structs, enums and type aliases.
pub const TYPES: &[&str] = &[
    "Tensor1",
    "Tensor2",
    "Tensor3",
    "Tensor4",
    "EigenProjDerivsT2",
    "EigenProjsT2",
    "EigenValMethod",
    "EigenValuesT2",
    "HaberaZilian",
    "LinElasticity",
    "Material",
    "Metadata",
    "PiezoDatabase",
    "PolarAlgo",
    "ReferenceEigenDyads",
    "ReferencePolarDecomp",
    "SampleTensor2",
    "SamplesTensor2",
    "SamplesTensor3",
    "SamplesTensor4",
    "Units",
    "VoigtReussHill",
    "WorkspaceDeriv2Lode",
    "StrError",
    "Result",
    "Option",
    "Vec",
    "String",
    "Matrix",
    "Vector",
    "f64",
    "usize",
    "bool",
];

/// Free functions.
pub const FUNCTIONS: &[&str] = &[
    "deriv2_invariant_jj3",
    "deriv2_invariant_lode",
    "deriv_squared_tensor",
    "internal_stability_tensor",
    "mat_approx_eq",
    "mat_mat_mul",
    "mat_t_mat_mul",
    "polar_decomp",
    "qsd_fn",
    "ssd_fn",
    "t1_dot_t3",
    "t2_dot_t1",
    "t2_matmulx",
    "t3_ddot_t2",
    "t4_add",
    "t4_ddot_t2",
    "voigt_reuss_hill",
];

/// Methods.
pub const METHODS: &[&str] = &[
    "abs",
    "add",
    "as_std_matrix",
    "calculate",
    "determinant",
    "diagonal",
    "eigenvalues_sym",
    "from",
    "from_file",
    "from_matrix",
    "from_std_matrix",
    "get",
    "info",
    "insert",
    "inverse",
    "max",
    "moduli",
    "new",
    "norm",
    "scientific",
];

/// Prominent locals.
pub const VARIABLES: &[&str] = &[
    "D", "aa", "aa_recon", "b", "c", "cc", "d", "db", "dd", "e", "ee", "eig", "eps", "ff", "hh",
    "lam_cc", "lam_ll", "ll", "mat", "max_diff", "p", "projs", "rr", "sig", "sigma", "ss", "uu",
    "vals", "work",
];

/// Printing, testing and other macros.
pub const BUILTINS: &[&str] = &[
    "assert",
    "assert_eq",
    "format",
    "format_scientific",
    "panic",
    "print",
    "println",
    "unwrap",
    "vec",
    "write",
    "writeln",
];
