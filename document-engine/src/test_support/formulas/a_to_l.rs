//! The witnesses for the functions whose names sort before `M`, in the manifest's order.

use super::{Over, Shape, ShapeKind, Witness};

pub(super) const WITNESSES: &[Witness] = &[
    Witness {
        function: "ABS",
        call: "ABS(-3)",
        shapes: &[
            Shape {
                call: "ABS(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ABS(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ABS(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ACOS",
        call: "ACOS(0.5)",
        shapes: &[
            Shape {
                call: "ACOS(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ACOS(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ACOS(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ADDRESS",
        call: "ADDRESS(2,3)",
        shapes: &[
            Shape {
                call: "ADDRESS(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ADDRESS(Data!H1,3)",
                kind: ShapeKind::Text,
            },
            Shape {
                // The A1 flag is left out and the sheet name stated after it.
                call: "ADDRESS(2,3,1,,\"Data\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "ADDRESS(Data!A1:A2,1)",
            rows: 2,
            cols: 1,
        }),
    },
    Witness {
        function: "AND",
        call: "AND(TRUE,FALSE)",
        shapes: &[
            Shape {
                call: "AND(Data!G1,TRUE)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "AND(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
            Shape {
                call: "AND(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "ACOSH",
        call: "ACOSH(2)",
        shapes: &[
            Shape {
                call: "ACOSH(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ACOSH(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ACOSH(Data!B1:B4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ARABIC",
        call: "ARABIC(\"IV\")",
        shapes: &[Shape {
            call: "ARABIC(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ARABIC(ROMAN(Data!A1:A4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ARRAYTOTEXT",
        call: "ARRAYTOTEXT(Data!A1:A4,0)",
        shapes: &[
            Shape {
                call: "ARRAYTOTEXT(Data!A1:A4,Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ARRAYTOTEXT(Data!A1:A4)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "ASIN",
        call: "ASIN(0.5)",
        shapes: &[
            Shape {
                call: "ASIN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ASIN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ASIN(Data!D1:D3)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "ASINH",
        call: "ASINH(0.5)",
        shapes: &[
            Shape {
                call: "ASINH(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ASINH(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ASINH(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ATAN",
        call: "ATAN(1)",
        shapes: &[
            Shape {
                call: "ATAN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ATAN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ATAN(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ATAN2",
        call: "ATAN2(1,1)",
        shapes: &[
            Shape {
                call: "ATAN2(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ATAN2(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ATAN2(Data!A1:A4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ATANH",
        call: "ATANH(0.5)",
        shapes: &[
            Shape {
                call: "ATANH(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ATANH(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ATANH(Data!D1:D3)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "AVEDEV",
        call: "AVEDEV(1,2,3,4)",
        shapes: &[
            Shape {
                call: "AVEDEV(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "AVEDEV(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "AVERAGE",
        call: "AVERAGE(1,2,3,4)",
        shapes: &[
            Shape {
                call: "AVERAGE(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "AVERAGE(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "AVERAGEIF",
        call: "AVERAGEIF(Data!A1:A4,\">2\",Data!B1:B4)",
        shapes: &[
            Shape {
                call: "AVERAGEIF(Data!G1,\">2\",Data!B1:B4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "AVERAGEIF(Data!A1:A4,\">2\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "AVERAGEIFS",
        call: "AVERAGEIFS(Data!B1:B4,Data!A1:A4,\">2\")",
        shapes: &[Shape {
            call: "AVERAGEIFS(Data!G1:G3,Data!A1:A3,\">2\")",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "BASE",
        call: "BASE(10,2,4)",
        shapes: &[
            Shape {
                call: "BASE(Data!G1,2,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BASE(10,2)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "BASE(Data!H1,2,4)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "BASE(Data!A1:A4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BIN2DEC",
        call: "BIN2DEC(\"1010\")",
        shapes: &[Shape {
            call: "BIN2DEC(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "BIN2DEC(DEC2BIN(Data!A1:A4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BIN2HEX",
        call: "BIN2HEX(\"1010\",4)",
        shapes: &[
            Shape {
                call: "BIN2HEX(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BIN2HEX(\"1010\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "BIN2HEX(DEC2BIN(Data!A1:A4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BIN2OCT",
        call: "BIN2OCT(\"1010\",4)",
        shapes: &[
            Shape {
                call: "BIN2OCT(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BIN2OCT(\"1010\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "BIN2OCT(DEC2BIN(Data!A1:A4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BITAND",
        call: "BITAND(6,3)",
        shapes: &[
            Shape {
                call: "BITAND(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BITAND(Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "BITAND(Data!A1:A4,3)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BITLSHIFT",
        call: "BITLSHIFT(4,1)",
        shapes: &[
            Shape {
                call: "BITLSHIFT(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BITLSHIFT(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "BITLSHIFT(Data!A1:A4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BITOR",
        call: "BITOR(6,3)",
        shapes: &[
            Shape {
                call: "BITOR(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BITOR(Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "BITOR(Data!A1:A4,3)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BITRSHIFT",
        call: "BITRSHIFT(8,1)",
        shapes: &[
            Shape {
                call: "BITRSHIFT(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BITRSHIFT(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "BITRSHIFT(Data!A1:A4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "BITXOR",
        call: "BITXOR(6,3)",
        shapes: &[
            Shape {
                call: "BITXOR(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "BITXOR(Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "BITXOR(Data!A1:A4,3)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CEILING",
        call: "CEILING(2.5,1)",
        shapes: &[
            Shape {
                call: "CEILING(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CEILING(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CEILING(Data!D1:D4,0.5)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CEILING.MATH",
        call: "CEILING.MATH(2.5,1)",
        shapes: &[
            Shape {
                call: "CEILING.MATH(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CEILING.MATH(2.5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "CEILING.MATH(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CEILING.MATH(Data!D1:D4,0.5)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CEILING.PRECISE",
        call: "CEILING.PRECISE(2.5,1)",
        shapes: &[
            Shape {
                call: "CEILING.PRECISE(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CEILING.PRECISE(2.5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "CEILING.PRECISE(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CEILING.PRECISE(Data!D1:D4,0.5)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CELL",
        call: "CELL(\"address\",Data!B2)",
        shapes: &[
            Shape {
                call: "CELL(\"address\",Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CELL(\"address\",Data!A1:B4)",
                kind: ShapeKind::Range,
            },
            Shape {
                call: "CELL(\"address\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "CHAR",
        call: "CHAR(65)",
        shapes: &[
            Shape {
                call: "CHAR(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CHAR(Data!H1+64)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CHAR(64+Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CHOOSE",
        call: "CHOOSE(2,10,20,30)",
        shapes: &[
            Shape {
                call: "CHOOSE(Data!G1,10,20,30)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CHOOSE(Data!H1,10,20,30)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "CHOOSECOLS",
        call: "SUM(CHOOSECOLS(Data!A1:B4,2))",
        shapes: &[
            Shape {
                call: "SUM(CHOOSECOLS(Data!G1,1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(CHOOSECOLS(Data!A1:B4,Data!H1))",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CHOOSECOLS(Data!A1:B4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CHOOSEROWS",
        call: "SUM(CHOOSEROWS(Data!A1:B4,2))",
        shapes: &[
            Shape {
                call: "SUM(CHOOSEROWS(Data!G1,1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(CHOOSEROWS(Data!A1:B4,Data!H1))",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CHOOSEROWS(Data!A1:B4,2)",
            rows: 1,
            cols: 2,
        }),
    },
    Witness {
        function: "CLEAN",
        call: "CLEAN(\"abc\")",
        shapes: &[Shape {
            call: "CLEAN(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "CLEAN(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CODE",
        call: "CODE(\"A\")",
        shapes: &[Shape {
            call: "CODE(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "CODE(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "COLUMN",
        call: "COLUMN(Data!C5)",
        shapes: &[
            Shape {
                call: "COLUMN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COLUMN(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
            Shape {
                call: "COLUMN()",
                kind: ShapeKind::Omitted,
            },
        ],
        // A reference answers one number per column it covers.
        array: Some(Over {
            call: "COLUMN(Data!A1:C1)",
            rows: 1,
            cols: 3,
        }),
    },
    Witness {
        function: "COLUMNS",
        call: "COLUMNS(Data!A1:C4)",
        shapes: &[
            Shape {
                call: "COLUMNS(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COLUMNS(Data!A1:B4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "COMBIN",
        call: "COMBIN(5,2)",
        shapes: &[
            Shape {
                call: "COMBIN(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COMBIN(Data!H1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "COMBIN(Data!B1:B4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "COMBINA",
        call: "COMBINA(5,2)",
        shapes: &[
            Shape {
                call: "COMBINA(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COMBINA(Data!H1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "COMBINA(Data!B1:B4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "COMPLEX",
        call: "COMPLEX(3,4,\"i\")",
        shapes: &[
            Shape {
                call: "COMPLEX(Data!G1,4,\"i\")",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COMPLEX(3,4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "COMPLEX(Data!H1,4,\"i\")",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "COMPLEX(Data!A1:A4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CONCAT",
        call: "CONCAT(\"a\",\"b\",\"c\")",
        shapes: &[
            Shape {
                call: "CONCAT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CONCAT(Data!C1:C4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "CONCATENATE",
        call: "CONCATENATE(\"a\",\"b\")",
        shapes: &[
            Shape {
                call: "CONCATENATE(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CONCATENATE(Data!C1:C4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "CORREL",
        call: "CORREL({1,2,3,4},{10,20,30,40})",
        shapes: &[
            Shape {
                call: "CORREL(Data!G1,Data!B1:B4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CORREL(Data!A1:A4,Data!B1:B4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "COS",
        call: "COS(0)",
        shapes: &[
            Shape {
                call: "COS(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COS(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "COS(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "COSH",
        call: "COSH(0)",
        shapes: &[
            Shape {
                call: "COSH(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COSH(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "COSH(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "COUNT",
        call: "COUNT(1,2,3)",
        shapes: &[
            Shape {
                call: "COUNT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COUNT(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "COUNTA",
        call: "COUNTA(1,\"a\",TRUE)",
        shapes: &[
            Shape {
                call: "COUNTA(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COUNTA(Data!C1:C4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "COUNTBLANK",
        call: "COUNTBLANK(Data!K1:K4)",
        shapes: &[
            Shape {
                call: "COUNTBLANK(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COUNTBLANK(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "COUNTIF",
        call: "COUNTIF(Data!A1:A4,\">2\")",
        shapes: &[Shape {
            call: "COUNTIF(Data!G1,\">2\")",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "COUNTIFS",
        call: "COUNTIFS(Data!A1:A4,\">2\",Data!B1:B4,\">20\")",
        shapes: &[Shape {
            call: "COUNTIFS(Data!G1:G3,\">2\",Data!A1:A3,\">20\")",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "COVARIANCE.P",
        call: "COVARIANCE.P({1,2,3,4},{10,20,30,40})",
        shapes: &[
            Shape {
                call: "COVARIANCE.P(Data!G1,Data!B1:B4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COVARIANCE.P(Data!A1:A4,Data!B1:B4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "COVARIANCE.S",
        call: "COVARIANCE.S({1,2,3,4},{10,20,30,40})",
        shapes: &[
            Shape {
                call: "COVARIANCE.S(Data!G1,Data!B1:B4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "COVARIANCE.S(Data!A1:A4,Data!B1:B4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "CUMIPMT",
        call: "CUMIPMT(0.05,10,1000,1,10,0)",
        shapes: &[
            Shape {
                call: "CUMIPMT(Data!G1,10,1000,1,10,0)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CUMIPMT(Data!H1,10,1000,1,10,0)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CUMIPMT(Data!D1:D4,10,1000,1,10,0)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "CUMPRINC",
        call: "CUMPRINC(0.05,10,1000,1,10,0)",
        shapes: &[
            Shape {
                call: "CUMPRINC(Data!G1,10,1000,1,10,0)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CUMPRINC(Data!H1,10,1000,1,10,0)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "CUMPRINC(Data!D1:D4,10,1000,1,10,0)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DATE",
        call: "DATE(2024,1,15)",
        shapes: &[
            Shape {
                call: "DATE(Data!G1,1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DATE(Data!H1,1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DATE(2024,Data!A1:A4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DATEDIF",
        call: "DATEDIF(Data!E1,Data!E4,\"d\")",
        shapes: &[
            Shape {
                call: "DATEDIF(Data!G1,Data!E4,\"d\")",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DATEDIF(Data!H1,Data!E4,\"d\")",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DATEDIF(Data!E1:E4,Data!E4,\"d\")",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DATEVALUE",
        call: "DATEVALUE(\"2024-01-15\")",
        shapes: &[Shape {
            call: "DATEVALUE(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "DATEVALUE({\"2024-01-01\";\"2024-01-02\";\"2024-01-03\"})",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "DAVERAGE",
        call: "DAVERAGE(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DAVERAGE(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DAY",
        call: "DAY(Data!E1)",
        shapes: &[
            Shape {
                call: "DAY(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DAY(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DAY(Data!E1:E4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DAYS",
        call: "DAYS(Data!E4,Data!E1)",
        shapes: &[
            Shape {
                call: "DAYS(Data!G1,Data!E1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DAYS(Data!H1,Data!E1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DAYS(Data!E1:E4,Data!E1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DAYS360",
        call: "DAYS360(Data!E1,Data!E4,FALSE)",
        shapes: &[
            Shape {
                call: "DAYS360(Data!G1,Data!E4,FALSE)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DAYS360(Data!E1,Data!E4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DAYS360(Data!H1,Data!E4,FALSE)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DAYS360(Data!E1:E4,Data!E4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DB",
        call: "DB(1000,100,5,1,12)",
        shapes: &[
            Shape {
                call: "DB(Data!G1,100,5,1,12)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DB(1000,100,5,1)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DB(Data!H1,100,5,1,12)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DB(1000,Data!A1:A4,5,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DCOUNT",
        call: "DCOUNT(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DCOUNT(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DCOUNTA",
        call: "DCOUNTA(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DCOUNTA(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DDB",
        call: "DDB(1000,100,5,1,2)",
        shapes: &[
            Shape {
                call: "DDB(Data!G1,100,5,1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DDB(1000,100,5,1)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DDB(Data!H1,100,5,1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DDB(1000,Data!A1:A4,5,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DEC2BIN",
        call: "DEC2BIN(10,8)",
        shapes: &[
            Shape {
                call: "DEC2BIN(Data!G1,8)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DEC2BIN(10)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DEC2BIN(Data!H1,8)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DEC2BIN(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DEC2HEX",
        call: "DEC2HEX(10,4)",
        shapes: &[
            Shape {
                call: "DEC2HEX(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DEC2HEX(10)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DEC2HEX(Data!H1,4)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DEC2HEX(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DEC2OCT",
        call: "DEC2OCT(10,4)",
        shapes: &[
            Shape {
                call: "DEC2OCT(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DEC2OCT(10)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DEC2OCT(Data!H1,4)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DEC2OCT(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DECIMAL",
        call: "DECIMAL(\"1010\",2)",
        shapes: &[
            Shape {
                call: "DECIMAL(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DECIMAL(\"1010\",Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DECIMAL(Data!C1:C4,36)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DEGREES",
        call: "DEGREES(3.141592653589793)",
        shapes: &[
            Shape {
                call: "DEGREES(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DEGREES(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DEGREES(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DELTA",
        call: "DELTA(5,5)",
        shapes: &[
            Shape {
                call: "DELTA(Data!G1,5)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DELTA(5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DELTA(Data!H1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DELTA(Data!A1:A4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DEVSQ",
        call: "DEVSQ(1,2,3,4)",
        shapes: &[
            Shape {
                call: "DEVSQ(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DEVSQ(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "DGET",
        call: "DGET(Data!L1:N4,\"Amount\",Data!L1:L2)",
        shapes: &[Shape {
            call: "DGET(Data!G1,\"Amount\",Data!L1:L2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DMAX",
        call: "DMAX(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DMAX(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DMIN",
        call: "DMIN(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DMIN(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DOLLAR",
        call: "DOLLAR(1234.567,1)",
        shapes: &[
            Shape {
                call: "DOLLAR(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DOLLAR(1234.567)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "DOLLAR(Data!H1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DOLLAR(Data!D1:D4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DOLLARDE",
        call: "DOLLARDE(1.02,16)",
        shapes: &[
            Shape {
                call: "DOLLARDE(Data!G1,16)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DOLLARDE(Data!H1,16)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DOLLARDE(Data!D1:D4,16)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DOLLARFR",
        call: "DOLLARFR(1.125,16)",
        shapes: &[
            Shape {
                call: "DOLLARFR(Data!G1,16)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "DOLLARFR(Data!H1,16)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DOLLARFR(Data!D1:D4,16)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "DPRODUCT",
        call: "DPRODUCT(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DPRODUCT(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DROP",
        call: "SUM(DROP(Data!A1:B4,1,1))",
        shapes: &[
            Shape {
                call: "SUM(DROP(Data!G1,1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(DROP(Data!A1:B4,1))",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "SUM(DROP(Data!A1:B4,Data!H1))",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "DROP(Data!A1:B4,1)",
            rows: 3,
            cols: 2,
        }),
    },
    Witness {
        function: "DSTDEV",
        call: "DSTDEV(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DSTDEV(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DSTDEVP",
        call: "DSTDEVP(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DSTDEVP(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DSUM",
        call: "DSUM(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DSUM(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DVAR",
        call: "DVAR(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DVAR(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "DVARP",
        call: "DVARP(Data!L1:N4,\"Amount\",Data!P1:P2)",
        shapes: &[Shape {
            call: "DVARP(Data!G1,\"Amount\",Data!P1:P2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "EDATE",
        call: "EDATE(Data!E1,1)",
        shapes: &[
            Shape {
                call: "EDATE(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "EDATE(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "EDATE(Data!E1:E4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "EFFECT",
        call: "EFFECT(0.05,12)",
        shapes: &[
            Shape {
                call: "EFFECT(Data!G1,12)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "EFFECT(Data!H1,12)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "EFFECT(Data!D1:D4,12)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "EOMONTH",
        call: "EOMONTH(Data!E1,0)",
        shapes: &[
            Shape {
                call: "EOMONTH(Data!G1,0)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "EOMONTH(Data!H1,0)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "EOMONTH(Data!E1:E4,0)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ERF",
        call: "ERF(0.5,1)",
        shapes: &[
            Shape {
                call: "ERF(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ERF(0.5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "ERF(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ERF(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ERFC",
        call: "ERFC(0.5)",
        shapes: &[
            Shape {
                call: "ERFC(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ERFC(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ERFC(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ERROR.TYPE",
        call: "ERROR.TYPE(Data!G1)",
        shapes: &[Shape {
            call: "ERROR.TYPE(Data!G2)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ERROR.TYPE(Data!G1:G3)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "EVEN",
        call: "EVEN(3)",
        shapes: &[
            Shape {
                call: "EVEN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "EVEN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "EVEN(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "EXACT",
        call: "EXACT(\"abc\",\"abc\")",
        shapes: &[Shape {
            call: "EXACT(Data!G1,\"abc\")",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "EXACT(Data!C1:C4,\"alpha\")",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "EXP",
        call: "EXP(0)",
        shapes: &[
            Shape {
                call: "EXP(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "EXP(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "EXP(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "EXPAND",
        call: "SUM(EXPAND(Data!A1:B4,5,2,0))",
        shapes: &[
            Shape {
                call: "SUM(EXPAND(Data!G1,5,2,0))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(EXPAND(Data!A1:B4,5))",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "SUM(EXPAND(Data!A1:B4,Data!H1,2,0))",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "EXPAND(Data!A1:B4,5,2,0)",
            rows: 5,
            cols: 2,
        }),
    },
    Witness {
        function: "FACT",
        call: "FACT(5)",
        shapes: &[
            Shape {
                call: "FACT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FACT(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FACT(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "FACTDOUBLE",
        call: "FACTDOUBLE(5)",
        shapes: &[
            Shape {
                call: "FACTDOUBLE(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FACTDOUBLE(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FACTDOUBLE(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "FALSE",
        call: "FALSE()",
        shapes: &[],
        array: None,
    },
    Witness {
        function: "FILTER",
        call: "SUM(FILTER(Data!A1:B4,Data!A1:A4>2,0))",
        shapes: &[
            Shape {
                call: "SUM(FILTER(Data!A1:B4,Data!G1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(FILTER(Data!A1:B4,Data!A1:A4>2))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "FILTER(Data!A1:B4,Data!A1:A4>2)",
            rows: 2,
            cols: 2,
        }),
    },
    Witness {
        function: "FIND",
        call: "FIND(\"l\",\"alpha\",1)",
        shapes: &[
            Shape {
                call: "FIND(Data!G1,\"alpha\",1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FIND(\"l\",\"alpha\")",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "FIND(\"l\",\"alpha\",Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FIND(\"a\",Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "FIXED",
        call: "FIXED(1234.567,1)",
        shapes: &[
            Shape {
                call: "FIXED(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FIXED(1234.567)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "FIXED(Data!H1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FIXED(Data!D1:D4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "FLOOR",
        call: "FLOOR(2.5,1)",
        shapes: &[
            Shape {
                call: "FLOOR(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FLOOR(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FLOOR(Data!D1:D4,0.5)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "FLOOR.MATH",
        call: "FLOOR.MATH(2.5,1)",
        shapes: &[
            Shape {
                call: "FLOOR.MATH(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FLOOR.MATH(2.5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "FLOOR.MATH(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FLOOR.MATH(Data!D1:D4,0.5)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "FLOOR.PRECISE",
        call: "FLOOR.PRECISE(2.5,1)",
        shapes: &[
            Shape {
                call: "FLOOR.PRECISE(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FLOOR.PRECISE(2.5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "FLOOR.PRECISE(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FLOOR.PRECISE(Data!D1:D4,0.5)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "FORECAST",
        call: "FORECAST(3,Data!B1:B4,Data!A1:A4)",
        shapes: &[
            Shape {
                call: "FORECAST(Data!G1,Data!B1:B4,Data!A1:A4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FORECAST(Data!H1,Data!B1:B4,Data!A1:A4)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "FORECAST.LINEAR",
        call: "FORECAST.LINEAR(3,Data!B1:B4,Data!A1:A4)",
        shapes: &[
            Shape {
                call: "FORECAST.LINEAR(Data!G1,Data!B1:B4,Data!A1:A4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FORECAST.LINEAR(Data!H1,Data!B1:B4,Data!A1:A4)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "FORMULATEXT",
        call: "FORMULATEXT(Data!T1)",
        shapes: &[
            Shape {
                call: "FORMULATEXT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FORMULATEXT(Data!T1:T2)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "FREQUENCY",
        call: "SUM(FREQUENCY(Data!A1:A4,Data!R1:R2))",
        shapes: &[Shape {
            call: "SUM(FREQUENCY(Data!G1,Data!R1:R2))",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "FREQUENCY(Data!A1:A4,Data!R1:R2)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "FV",
        call: "FV(0.05,10,-100,0,0)",
        shapes: &[
            Shape {
                call: "FV(Data!G1,10,-100,0,0)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "FV(0.05,10,-100)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "FV(Data!H1,10,-100,0,0)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "FV(Data!D1:D4,10,-100)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "GCD",
        call: "GCD(12,18)",
        shapes: &[
            Shape {
                call: "GCD(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "GCD(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "GEOMEAN",
        call: "GEOMEAN(1,2,4)",
        shapes: &[
            Shape {
                call: "GEOMEAN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "GEOMEAN(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "GESTEP",
        call: "GESTEP(5,4)",
        shapes: &[
            Shape {
                call: "GESTEP(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "GESTEP(5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "GESTEP(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "GESTEP(Data!A1:A4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "HARMEAN",
        call: "HARMEAN(1,2,4)",
        shapes: &[
            Shape {
                call: "HARMEAN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "HARMEAN(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "HEX2BIN",
        call: "HEX2BIN(\"F\",4)",
        shapes: &[
            Shape {
                call: "HEX2BIN(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "HEX2BIN(\"F\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "HEX2BIN(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "HEX2DEC",
        call: "HEX2DEC(\"FF\")",
        shapes: &[Shape {
            call: "HEX2DEC(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "HEX2DEC(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "HEX2OCT",
        call: "HEX2OCT(\"F\",4)",
        shapes: &[
            Shape {
                call: "HEX2OCT(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "HEX2OCT(\"F\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "HEX2OCT(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "HLOOKUP",
        call: "HLOOKUP(2,Data!I6:L7,2,FALSE)",
        shapes: &[
            Shape {
                call: "HLOOKUP(Data!G1,Data!I6:L7,2,FALSE)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "HLOOKUP(2,Data!I6:L7,2)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "HLOOKUP(Data!H1,Data!I6:L7,2,FALSE)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "HOUR",
        call: "HOUR(Data!E1)",
        shapes: &[
            Shape {
                call: "HOUR(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "HOUR(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "HOUR(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "HSTACK",
        call: "SUM(HSTACK(Data!A1:A2,Data!B1:B2))",
        shapes: &[Shape {
            call: "SUM(HSTACK(Data!G1,Data!B1:B2))",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "HSTACK(Data!A1:A2,Data!B1:B2)",
            rows: 2,
            cols: 2,
        }),
    },
    Witness {
        function: "IF",
        call: "IF(TRUE,1,2)",
        shapes: &[
            Shape {
                call: "IF(Data!G1,1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "IF(TRUE,1)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "IFERROR",
        call: "IFERROR(Data!G1,0)",
        shapes: &[Shape {
            call: "IFERROR(Data!G2,0)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "IFNA",
        call: "IFNA(Data!G2,0)",
        shapes: &[Shape {
            call: "IFNA(Data!G1,0)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "IFS",
        call: "IFS(TRUE,1,TRUE,2)",
        shapes: &[Shape {
            call: "IFS(Data!G1,1,TRUE,2)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "IMABS",
        call: "IMABS(\"3+4i\")",
        shapes: &[Shape {
            call: "IMABS(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMABS(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMAGINARY",
        call: "IMAGINARY(\"3+4i\")",
        shapes: &[Shape {
            call: "IMAGINARY(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMAGINARY(COMPLEX(Data!A1:A4,Data!B1:B4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMCONJUGATE",
        call: "IMCONJUGATE(\"3+4i\")",
        shapes: &[Shape {
            call: "IMCONJUGATE(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMCONJUGATE(COMPLEX(Data!A1:A4,Data!B1:B4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMCOS",
        call: "IMCOS(\"1+i\")",
        shapes: &[Shape {
            call: "IMCOS(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMCOS(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMDIV",
        call: "IMDIV(\"3+4i\",\"1+i\")",
        shapes: &[Shape {
            call: "IMDIV(Data!G1,\"1+i\")",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMDIV(COMPLEX(Data!A1:A4,1),COMPLEX(1,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMEXP",
        call: "IMEXP(\"1+i\")",
        shapes: &[Shape {
            call: "IMEXP(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMEXP(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMLN",
        call: "IMLN(\"1+i\")",
        shapes: &[Shape {
            call: "IMLN(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMLN(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMLOG10",
        call: "IMLOG10(\"1+i\")",
        shapes: &[Shape {
            call: "IMLOG10(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMLOG10(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMLOG2",
        call: "IMLOG2(\"1+i\")",
        shapes: &[Shape {
            call: "IMLOG2(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMLOG2(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMPOWER",
        call: "IMPOWER(\"1+i\",2)",
        shapes: &[
            Shape {
                call: "IMPOWER(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "IMPOWER(\"1+i\",Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "IMPOWER(COMPLEX(Data!A1:A4,1),2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMPRODUCT",
        call: "IMPRODUCT(\"2+3i\",\"1-i\")",
        shapes: &[
            Shape {
                call: "IMPRODUCT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "IMPRODUCT(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "IMREAL",
        call: "IMREAL(\"3+4i\")",
        shapes: &[Shape {
            call: "IMREAL(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMREAL(COMPLEX(Data!A1:A4,Data!B1:B4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMSIN",
        call: "IMSIN(\"1+i\")",
        shapes: &[Shape {
            call: "IMSIN(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMSIN(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMSQRT",
        call: "IMSQRT(\"3+4i\")",
        shapes: &[Shape {
            call: "IMSQRT(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMSQRT(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMSUB",
        call: "IMSUB(\"3+4i\",\"1+i\")",
        shapes: &[Shape {
            call: "IMSUB(Data!G1,\"1+i\")",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMSUB(COMPLEX(Data!A1:A4,1),COMPLEX(1,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IMSUM",
        call: "IMSUM(\"1+i\",\"2-i\")",
        shapes: &[
            Shape {
                call: "IMSUM(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "IMSUM(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "IMTAN",
        call: "IMTAN(\"1+i\")",
        shapes: &[Shape {
            call: "IMTAN(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "IMTAN(COMPLEX(Data!A1:A4,1))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "INDEX",
        call: "INDEX(Data!A1:B4,2,2)",
        shapes: &[
            Shape {
                call: "INDEX(Data!G1,2,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "INDEX(Data!A1:A4,2)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "INDEX(Data!A1:B4,Data!H1,2)",
                kind: ShapeKind::Text,
            },
            Shape {
                call: "INDEX(Data!U1,1)",
                kind: ShapeKind::Range,
            },
        ],
        // An array of row numbers answers the rows it names, stacked down.
        array: Some(Over {
            call: "INDEX(Data!A1:B4,{1;2})",
            rows: 2,
            cols: 2,
        }),
    },
    Witness {
        function: "INDIRECT",
        call: "INDIRECT(\"Data!B2\",TRUE)",
        shapes: &[
            Shape {
                call: "INDIRECT(Data!G1,TRUE)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "INDIRECT(\"Data!B2\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "INFO",
        call: "INFO(\"numfile\")",
        shapes: &[Shape {
            call: "INFO(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "INT",
        call: "INT(2.9)",
        shapes: &[
            Shape {
                call: "INT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "INT(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "INT(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "INTERCEPT",
        call: "INTERCEPT({10,20,30,40},{1,2,3,4})",
        shapes: &[
            Shape {
                call: "INTERCEPT(Data!G1,Data!A1:A4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "INTERCEPT(Data!B1:B4,Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "IPMT",
        call: "IPMT(0.05,1,10,1000,0,0)",
        shapes: &[
            Shape {
                call: "IPMT(Data!G1,1,10,1000,0,0)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "IPMT(0.05,1,10,1000)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "IPMT(Data!H1,1,10,1000,0,0)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "IPMT(Data!D1:D4,1,10,1000)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "IRR",
        call: "IRR({-100,30,40,50},0.1)",
        shapes: &[
            Shape {
                call: "IRR(Data!G1:G3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "IRR({-100,30,40,50})",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "ISBLANK",
        call: "ISBLANK(Data!K4)",
        shapes: &[Shape {
            call: "ISBLANK(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ISBLANK(Data!K1:K4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISERROR",
        call: "ISERROR(Data!H1)",
        shapes: &[Shape {
            call: "ISERROR(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ISERROR(Data!G1:G3)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "ISEVEN",
        call: "ISEVEN(4)",
        shapes: &[
            Shape {
                call: "ISEVEN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ISEVEN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ISEVEN(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISFORMULA",
        call: "ISFORMULA(Data!T1)",
        shapes: &[
            Shape {
                call: "ISFORMULA(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ISFORMULA(Data!T1:T2)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "ISLOGICAL",
        call: "ISLOGICAL(Data!F1)",
        shapes: &[Shape {
            call: "ISLOGICAL(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ISLOGICAL(Data!F1:F2)",
            rows: 2,
            cols: 1,
        }),
    },
    Witness {
        function: "ISNA",
        call: "ISNA(Data!H1)",
        shapes: &[Shape {
            call: "ISNA(Data!G2)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ISNA(Data!G1:G3)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "ISNONTEXT",
        call: "ISNONTEXT(Data!A1)",
        shapes: &[Shape {
            call: "ISNONTEXT(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ISNONTEXT(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISNUMBER",
        call: "ISNUMBER(Data!A1)",
        shapes: &[Shape {
            call: "ISNUMBER(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ISNUMBER(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISO.CEILING",
        call: "ISO.CEILING(2.5,1)",
        shapes: &[
            Shape {
                call: "ISO.CEILING(Data!G1,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ISO.CEILING(2.5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "ISO.CEILING(Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ISO.CEILING(Data!D1:D4,0.5)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISODD",
        call: "ISODD(3)",
        shapes: &[
            Shape {
                call: "ISODD(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ISODD(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ISODD(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISOWEEKNUM",
        call: "ISOWEEKNUM(Data!E1)",
        shapes: &[
            Shape {
                call: "ISOWEEKNUM(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ISOWEEKNUM(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ISOWEEKNUM(Data!E1:E4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISPMT",
        call: "ISPMT(0.05,1,10,1000)",
        shapes: &[
            Shape {
                call: "ISPMT(Data!G1,1,10,1000)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ISPMT(Data!H1,1,10,1000)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ISPMT(Data!D1:D4,1,10,1000)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ISREF",
        call: "ISREF(Data!A1)",
        shapes: &[
            Shape {
                call: "ISREF(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ISREF(Data!A1:B4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "ISTEXT",
        call: "ISTEXT(Data!C1)",
        shapes: &[Shape {
            call: "ISTEXT(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "ISTEXT(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "LARGE",
        call: "LARGE({1,2,3,4},2)",
        shapes: &[
            Shape {
                call: "LARGE(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "LARGE(Data!A1:A4,2)",
                kind: ShapeKind::Range,
            },
            Shape {
                call: "LARGE(Data!A1:A4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "LCM",
        call: "LCM(4,6)",
        shapes: &[
            Shape {
                call: "LCM(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "LCM(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "LEFT",
        call: "LEFT(Data!C1,2)",
        shapes: &[
            Shape {
                call: "LEFT(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "LEFT(Data!C1)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "LEFT(Data!C1,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "LEFT(Data!C1:C4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "LEN",
        call: "LEN(Data!C1)",
        shapes: &[Shape {
            call: "LEN(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "LEN(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "LET",
        call: "LET(x,1,x+1)",
        shapes: &[
            Shape {
                call: "LET(x,Data!G1,x+1)",
                kind: ShapeKind::Error,
            },
            // A name takes what it is given: a range binding is the range, not its corner.
            Shape {
                call: "LET(r,Data!A1:A4,SUM(r))",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "LN",
        call: "LN(2)",
        shapes: &[
            Shape {
                call: "LN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "LN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "LN(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "LOG",
        call: "LOG(8,2)",
        shapes: &[
            Shape {
                call: "LOG(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "LOG(8)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "LOG(8,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "LOG(Data!B1:B4,10)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "LOG10",
        call: "LOG10(100)",
        shapes: &[
            Shape {
                call: "LOG10(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "LOG10(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "LOG10(Data!B1:B4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "LOOKUP",
        call: "LOOKUP(3,Data!R1:R3,Data!S1:S3)",
        shapes: &[
            Shape {
                call: "LOOKUP(Data!G1,Data!R1:R3,Data!S1:S3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "LOOKUP(3,Data!R1:R3)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "LOOKUP(Data!H1,Data!R1:R3,Data!S1:S3)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "LOWER",
        call: "LOWER(\"ABC\")",
        shapes: &[Shape {
            call: "LOWER(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "LOWER(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
];
