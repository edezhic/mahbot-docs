//! The witnesses for the functions whose names sort from `M` on, in the manifest's order.

use super::{Over, Shape, ShapeKind, Witness};

pub(super) const WITNESSES: &[Witness] = &[
    Witness {
        function: "MATCH",
        call: "MATCH(3,Data!A1:A4,0)",
        shapes: &[
            Shape {
                call: "MATCH(Data!G1,Data!A1:A4,0)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MATCH(Data!H1,Data!A1:A4,0)",
                kind: ShapeKind::Text,
            },
            Shape {
                call: "MATCH(3,Data!A1:A4)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "MAX",
        call: "MAX(1,2,3,4)",
        shapes: &[
            Shape {
                call: "MAX(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MAX(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "MAXIFS",
        call: "MAXIFS(Data!B1:B4,Data!A1:A4,\">2\")",
        shapes: &[Shape {
            call: "MAXIFS(Data!G1:G4,Data!A1:A4,\">2\")",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "MAXIFS(Data!B1:B4,Data!A1:A4,{\">1\",\">2\"})",
            rows: 1,
            cols: 2,
        }),
    },
    Witness {
        function: "MEDIAN",
        call: "MEDIAN(1,2,3,4)",
        shapes: &[
            Shape {
                call: "MEDIAN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MEDIAN(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "MID",
        call: "MID(Data!C1,2,3)",
        shapes: &[
            Shape {
                call: "MID(Data!G1,2,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MID(Data!C1,Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "MID(Data!C1:C4,1,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "MIN",
        call: "MIN(1,2,3,4)",
        shapes: &[
            Shape {
                call: "MIN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MIN(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "MINIFS",
        call: "MINIFS(Data!B1:B4,Data!A1:A4,\">2\")",
        shapes: &[Shape {
            call: "MINIFS(Data!G1:G4,Data!A1:A4,\">2\")",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "MINUTE",
        call: "MINUTE(TIME(12,34,56))",
        shapes: &[
            Shape {
                call: "MINUTE(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MINUTE(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "MINUTE(TIME(Data!A1:A4,30,0))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "MIRR",
        call: "MIRR({-100,30,40,50},0.1,0.1)",
        shapes: &[Shape {
            call: "MIRR(Data!G1,0.1,0.1)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "MOD",
        call: "MOD(10,3)",
        shapes: &[
            Shape {
                call: "MOD(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MOD(Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "MOD(Data!A1:A4,3)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "MODE",
        call: "MODE(1,2,3,4,2,3,4)",
        shapes: &[
            Shape {
                call: "MODE(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MODE(Data!A1:A4,Data!A2:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "MODE.MULT",
        call: "SUM(MODE.MULT(1,2,3,4,2,3,4))",
        shapes: &[
            Shape {
                call: "SUM(MODE.MULT(Data!G1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(MODE.MULT(Data!A1:A4,Data!A2:A4))",
                kind: ShapeKind::Range,
            },
        ],
        array: Some(Over {
            call: "MODE.MULT(Data!A1:A4,Data!A2:A4)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "MODE.SNGL",
        call: "MODE.SNGL(1,2,3,4,2,3,4)",
        shapes: &[
            Shape {
                call: "MODE.SNGL(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MODE.SNGL(Data!A1:A4,Data!A2:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "MONTH",
        call: "MONTH(Data!E1)",
        shapes: &[
            Shape {
                call: "MONTH(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MONTH(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "MONTH(Data!E1:E4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "MROUND",
        call: "MROUND(10,3)",
        shapes: &[
            Shape {
                call: "MROUND(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MROUND(Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "MROUND(Data!A1:A4,3)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "MULTINOMIAL",
        call: "MULTINOMIAL(2,3)",
        shapes: &[
            Shape {
                call: "MULTINOMIAL(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "MULTINOMIAL(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "N",
        call: "N(5)",
        shapes: &[Shape {
            call: "N(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "N(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "NA",
        call: "NA()",
        shapes: &[],
        array: None,
    },
    Witness {
        function: "NETWORKDAYS",
        call: "NETWORKDAYS(Data!E1,Data!E4,Data!E1:E2)",
        shapes: &[
            Shape {
                call: "NETWORKDAYS(Data!G1,Data!E4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "NETWORKDAYS(Data!E1,Data!E4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "NETWORKDAYS(Data!H1,Data!E4)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "NETWORKDAYS.INTL",
        call: "NETWORKDAYS.INTL(Data!E1,Data!E4,11)",
        shapes: &[
            Shape {
                call: "NETWORKDAYS.INTL(Data!G1,Data!E4,11)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "NETWORKDAYS.INTL(Data!E1,Data!E4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "NETWORKDAYS.INTL(Data!H1,Data!E4,11)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "NOMINAL",
        call: "NOMINAL(0.1,4)",
        shapes: &[
            Shape {
                call: "NOMINAL(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "NOMINAL(Data!H1,4)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "NOMINAL(Data!D1:D4,4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "NOT",
        call: "NOT(TRUE)",
        shapes: &[Shape {
            call: "NOT(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "NOT(Data!F1:F2)",
            rows: 2,
            cols: 1,
        }),
    },
    Witness {
        function: "NPER",
        call: "NPER(0.05,-1000,1000,500,0)",
        shapes: &[
            Shape {
                call: "NPER(Data!G1,-1000,1000)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "NPER(0.05,-1000,1000)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "NPER(Data!H1,100,1000)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "NPER(Data!D1:D3,-1000,1000)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "NPV",
        call: "NPV(0.1,10,20,30,40)",
        shapes: &[
            Shape {
                call: "NPV(Data!G1,Data!B1:B4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "NPV(0.1,Data!B1:B4)",
                kind: ShapeKind::Range,
            },
            Shape {
                call: "NPV(Data!H1,Data!B1:B4)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "NUMBERVALUE",
        call: "NUMBERVALUE(\"1.234,5\",\",\",\".\")",
        shapes: &[
            Shape {
                call: "NUMBERVALUE(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "NUMBERVALUE(\"1.234,5\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "NUMBERVALUE(TEXT(Data!D1:D4,\"0.00\"))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "OCT2BIN",
        call: "OCT2BIN(17,6)",
        shapes: &[
            Shape {
                call: "OCT2BIN(Data!G1,6)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "OCT2BIN(17)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "OCT2BIN(DEC2OCT(Data!A1:A4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "OCT2DEC",
        call: "OCT2DEC(17)",
        shapes: &[Shape {
            call: "OCT2DEC(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "OCT2DEC(DEC2OCT(Data!A1:A4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "OCT2HEX",
        call: "OCT2HEX(17,4)",
        shapes: &[
            Shape {
                call: "OCT2HEX(Data!G1,4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "OCT2HEX(17)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "OCT2HEX(DEC2OCT(Data!A1:A4))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ODD",
        call: "ODD(2)",
        shapes: &[
            Shape {
                call: "ODD(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ODD(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ODD(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "OFFSET",
        call: "SUM(OFFSET(Data!A1,1,1,2,1))",
        shapes: &[
            Shape {
                call: "OFFSET(Data!G1,0,0)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(OFFSET(Data!A1,1,1))",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "OFFSET(Data!A1,Data!H1,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "OR",
        call: "OR(TRUE,FALSE)",
        shapes: &[
            Shape {
                call: "OR(Data!G1,TRUE)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "OR(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "PDURATION",
        call: "PDURATION(0.1,1000,2000)",
        shapes: &[
            Shape {
                call: "PDURATION(Data!G1,1000,2000)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PDURATION(Data!H1,1000,2000)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "PDURATION(Data!D1:D4,1000,2000)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "PEARSON",
        call: "PEARSON(Data!A1:A4,Data!B1:B4)",
        shapes: &[Shape {
            call: "PEARSON(Data!G1:G4,Data!B1:B4)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "PERCENTILE",
        call: "PERCENTILE(Data!A1:A4,0.5)",
        shapes: &[Shape {
            call: "PERCENTILE(Data!G1,0.5)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "PERCENTILE.EXC",
        call: "PERCENTILE.EXC(Data!A1:A4,0.5)",
        shapes: &[Shape {
            call: "PERCENTILE.EXC(Data!G1,0.5)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "PERCENTILE.INC",
        call: "PERCENTILE.INC(Data!A1:A4,0.5)",
        shapes: &[Shape {
            call: "PERCENTILE.INC(Data!G1,0.5)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "PERCENTRANK",
        call: "PERCENTRANK(Data!A1:A4,3,2)",
        shapes: &[
            Shape {
                call: "PERCENTRANK(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PERCENTRANK(Data!A1:A4,3)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "PERCENTRANK(Data!A1:A4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "PERCENTRANK.EXC",
        call: "PERCENTRANK.EXC(Data!A1:A4,3,2)",
        shapes: &[
            Shape {
                call: "PERCENTRANK.EXC(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PERCENTRANK.EXC(Data!A1:A4,3)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "PERCENTRANK.EXC(Data!A1:A4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "PERCENTRANK.INC",
        call: "PERCENTRANK.INC(Data!A1:A4,3,2)",
        shapes: &[
            Shape {
                call: "PERCENTRANK.INC(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PERCENTRANK.INC(Data!A1:A4,3)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "PERCENTRANK.INC(Data!A1:A4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "PERMUT",
        call: "PERMUT(5,2)",
        shapes: &[
            Shape {
                call: "PERMUT(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PERMUT(Data!H1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "PERMUT(Data!B1:B4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "PERMUTATIONA",
        call: "PERMUTATIONA(3,2)",
        shapes: &[
            Shape {
                call: "PERMUTATIONA(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PERMUTATIONA(Data!H1,2)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "PERMUTATIONA(Data!A1:A4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "PI",
        call: "PI()",
        shapes: &[],
        array: None,
    },
    Witness {
        function: "PMT",
        call: "PMT(0.05,10,1000,500,1)",
        shapes: &[
            Shape {
                call: "PMT(Data!G1,10,1000)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PMT(0.05,10,1000)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "PMT(Data!H1,10,1000)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "PMT(Data!D1:D4,10,1000)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "POWER",
        call: "POWER(2,10)",
        shapes: &[
            Shape {
                call: "POWER(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "POWER(Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "POWER(Data!A1:A4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "PPMT",
        call: "PPMT(0.05,1,10,1000,500,1)",
        shapes: &[
            Shape {
                call: "PPMT(Data!G1,1,10,1000)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PPMT(0.05,1,10,1000)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "PPMT(Data!H1,1,10,1000)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "PPMT(Data!D1:D4,1,10,1000)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "PRODUCT",
        call: "PRODUCT(2,3,4)",
        shapes: &[
            Shape {
                call: "PRODUCT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PRODUCT(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "PROPER",
        call: "PROPER(Data!C1)",
        shapes: &[Shape {
            call: "PROPER(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "PROPER(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "PV",
        call: "PV(0.05,10,-100,500,1)",
        shapes: &[
            Shape {
                call: "PV(Data!G1,10,-100)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "PV(0.05,10,-100)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "PV(Data!H1,10,-100)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "PV(Data!D1:D4,10,-100)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "QUARTILE",
        call: "QUARTILE(Data!A1:A4,1)",
        shapes: &[Shape {
            call: "QUARTILE(Data!G1,1)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "QUARTILE.EXC",
        call: "QUARTILE.EXC(Data!A1:A4,1)",
        shapes: &[Shape {
            call: "QUARTILE.EXC(Data!G1,1)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "QUARTILE.INC",
        call: "QUARTILE.INC(Data!A1:A4,1)",
        shapes: &[Shape {
            call: "QUARTILE.INC(Data!G1,1)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "QUOTIENT",
        call: "QUOTIENT(10,3)",
        shapes: &[
            Shape {
                call: "QUOTIENT(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "QUOTIENT(Data!H1,3)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "QUOTIENT(Data!B1:B4,3)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "RADIANS",
        call: "RADIANS(180)",
        shapes: &[
            Shape {
                call: "RADIANS(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "RADIANS(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "RADIANS(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "RANK",
        call: "RANK(2,Data!A1:A4,1)",
        shapes: &[
            Shape {
                call: "RANK(Data!G1,Data!A1:A4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "RANK(2,Data!A1:A4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "RANK(Data!H1,Data!A1:A4)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "RANK.AVG",
        call: "RANK.AVG(2,Data!A1:A4,1)",
        shapes: &[
            Shape {
                call: "RANK.AVG(Data!G1,Data!A1:A4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "RANK.AVG(2,Data!A1:A4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "RANK.AVG(Data!H1,Data!A1:A4)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "RANK.EQ",
        call: "RANK.EQ(2,Data!A1:A4,1)",
        shapes: &[
            Shape {
                call: "RANK.EQ(Data!G1,Data!A1:A4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "RANK.EQ(2,Data!A1:A4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "RANK.EQ(Data!H1,Data!A1:A4)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "RATE",
        call: "RATE(10,-100,500,0,0,0.1)",
        shapes: &[
            Shape {
                call: "RATE(Data!G1,-100,500)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "RATE(10,-100,500)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "RATE(10,-100,500,0,0,Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "REPLACE",
        call: "REPLACE(Data!K2,1,5,\"Goodbye\")",
        shapes: &[
            Shape {
                call: "REPLACE(Data!G1,1,5,\"X\")",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "REPLACE(Data!K2,Data!H1,2,\"X\")",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "REPLACE(Data!C1:C4,1,1,\"Z\")",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "REPT",
        call: "REPT(\"ab\",3)",
        shapes: &[
            Shape {
                call: "REPT(Data!G1,3)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "REPT(\"ab\",Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "REPT(Data!C1:C4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "RIGHT",
        call: "RIGHT(Data!K2,5)",
        shapes: &[
            Shape {
                call: "RIGHT(Data!G1,5)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "RIGHT(Data!K2)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "RIGHT(Data!K2,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "RIGHT(Data!C1:C4,2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ROMAN",
        call: "ROMAN(499,4)",
        shapes: &[
            Shape {
                call: "ROMAN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ROMAN(499)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "ROMAN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ROMAN(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ROUND",
        call: "ROUND(1.234,2)",
        shapes: &[
            Shape {
                call: "ROUND(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ROUND(1.234)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "ROUND(1.234,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ROUND(Data!D1:D4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ROUNDDOWN",
        call: "ROUNDDOWN(1.239,2)",
        shapes: &[
            Shape {
                call: "ROUNDDOWN(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ROUNDDOWN(1.239)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "ROUNDDOWN(1.239,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ROUNDDOWN(Data!D1:D4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ROUNDUP",
        call: "ROUNDUP(1.231,2)",
        shapes: &[
            Shape {
                call: "ROUNDUP(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ROUNDUP(1.231)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "ROUNDUP(1.231,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "ROUNDUP(Data!D1:D4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ROW",
        call: "ROW(Data!C5)",
        shapes: &[
            Shape {
                call: "ROW(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "ROW(Data!A1:C1)",
                kind: ShapeKind::Range,
            },
            Shape {
                call: "ROW()",
                kind: ShapeKind::Omitted,
            },
        ],
        // A reference answers one number per row it covers.
        array: Some(Over {
            call: "ROW(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "ROWS",
        call: "ROWS(Data!A1:C4)",
        shapes: &[Shape {
            call: "ROWS(Data!G1:G3)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "RRI",
        call: "RRI(10,1000,2000)",
        shapes: &[
            Shape {
                call: "RRI(Data!G1,1000,2000)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "RRI(Data!H1,1000,2000)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "RRI(Data!A1:A4,1000,2000)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "RSQ",
        call: "RSQ(Data!B1:B4,Data!A1:A4)",
        shapes: &[Shape {
            call: "RSQ(Data!G1:G4,Data!A1:A4)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "SEARCH",
        call: "SEARCH(\"a\",Data!C1,3)",
        shapes: &[
            Shape {
                call: "SEARCH(\"a\",Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SEARCH(\"a\",Data!C1)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "SEARCH(\"a\",Data!C1,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SEARCH(\"a\",Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SECOND",
        call: "SECOND(TIME(12,34,56))",
        shapes: &[
            Shape {
                call: "SECOND(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SECOND(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SECOND(TIME(Data!A1:A4,0,30))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SEQUENCE",
        call: "SUM(SEQUENCE(3,2,1,2))",
        shapes: &[
            Shape {
                call: "SUM(SEQUENCE(Data!G1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(SEQUENCE(3))",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "SUM(SEQUENCE(Data!H1))",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SEQUENCE(3)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "SERIESSUM",
        call: "SERIESSUM(2,1,1,{1,2,3})",
        shapes: &[
            Shape {
                call: "SERIESSUM(Data!G1,1,1,{1,2,3})",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SERIESSUM(2,1,1,Data!A1:A4)",
                kind: ShapeKind::Range,
            },
            Shape {
                call: "SERIESSUM(Data!H1,1,1,{1,2,3})",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "SHEET",
        call: "SHEET(Data!A1)",
        shapes: &[
            Shape {
                call: "SHEET(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SHEET()",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "SHEETS",
        call: "SHEETS(Data!A1:B2)",
        shapes: &[
            Shape {
                call: "SHEETS(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SHEETS()",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "SIGN",
        call: "SIGN(-3)",
        shapes: &[
            Shape {
                call: "SIGN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SIGN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SIGN(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SIN",
        call: "SIN(0)",
        shapes: &[
            Shape {
                call: "SIN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SIN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SIN(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SINH",
        call: "SINH(1)",
        shapes: &[
            Shape {
                call: "SINH(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SINH(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SINH(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SLN",
        call: "SLN(10000,1000,5)",
        shapes: &[
            Shape {
                call: "SLN(Data!G1,1000,5)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SLN(Data!H1,1000,5)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SLN(Data!B1:B4,0,10)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SLOPE",
        call: "SLOPE(Data!B1:B4,Data!A1:A4)",
        shapes: &[Shape {
            call: "SLOPE(Data!G1:G4,Data!A1:A4)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "SMALL",
        call: "SMALL(Data!A1:A4,2)",
        shapes: &[
            Shape {
                call: "SMALL(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SMALL(Data!A1:A4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "SORT",
        call: "SUM(SORT(Data!B1:B4,1,-1))",
        shapes: &[
            Shape {
                call: "SUM(SORT(Data!G1,1,-1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(SORT(Data!B1:B4))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "SORT(Data!B1:B4,1,-1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SORTBY",
        call: "SUM(SORTBY(Data!B1:B4,Data!A1:A4,-1))",
        shapes: &[
            Shape {
                call: "SUM(SORTBY(Data!G1:G4,Data!A1:A4,-1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(SORTBY(Data!B1:B4,Data!A1:A4))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "SORTBY(Data!B1:B4,Data!A1:A4,-1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SQRT",
        call: "SQRT(9)",
        shapes: &[
            Shape {
                call: "SQRT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SQRT(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SQRT(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SQRTPI",
        call: "SQRTPI(4)",
        shapes: &[
            Shape {
                call: "SQRTPI(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SQRTPI(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SQRTPI(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "STDEV",
        call: "STDEV(1,2,3,4)",
        shapes: &[
            Shape {
                call: "STDEV(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "STDEV(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "STDEV.P",
        call: "STDEV.P(1,2,3,4)",
        shapes: &[
            Shape {
                call: "STDEV.P(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "STDEV.P(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "STDEV.S",
        call: "STDEV.S(1,2,3,4)",
        shapes: &[
            Shape {
                call: "STDEV.S(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "STDEV.S(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "STDEVA",
        call: "STDEVA(1,2,3,4)",
        shapes: &[
            Shape {
                call: "STDEVA(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "STDEVA(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "STDEVP",
        call: "STDEVP(1,2,3,4)",
        shapes: &[
            Shape {
                call: "STDEVP(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "STDEVP(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "STDEVPA",
        call: "STDEVPA(1,2,3,4)",
        shapes: &[
            Shape {
                call: "STDEVPA(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "STDEVPA(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "SUBSTITUTE",
        call: "SUBSTITUTE(Data!K2,\"o\",\"0\",2)",
        shapes: &[
            Shape {
                call: "SUBSTITUTE(Data!G1,\"o\",\"0\")",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUBSTITUTE(Data!K2,\"o\",\"0\")",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "SUBSTITUTE(Data!K2,\"o\",\"0\",Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SUBSTITUTE(Data!C1:C4,\"a\",\"A\")",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "SUBTOTAL",
        call: "SUBTOTAL(9,1,2,3,4)",
        shapes: &[
            Shape {
                call: "SUBTOTAL(Data!G1,Data!A1:A4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUBTOTAL(9,Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "SUM",
        call: "SUM(1,2,3,4)",
        shapes: &[
            Shape {
                call: "SUM(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "SUMIF",
        call: "SUMIF(Data!A1:A4,\">2\",Data!B1:B4)",
        shapes: &[
            Shape {
                call: "SUMIF(Data!G1:G4,\">2\",Data!B1:B4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUMIF(Data!A1:A4,\">2\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "SUMIF(Data!A1:A4,{\">2\",\">3\"},Data!B1:B4)",
            rows: 1,
            cols: 2,
        }),
    },
    Witness {
        function: "SUMIFS",
        call: "SUMIFS(Data!B1:B4,Data!A1:A4,\">2\")",
        shapes: &[Shape {
            call: "SUMIFS(Data!G1:G4,Data!A1:A4,\">2\")",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "SUMPRODUCT",
        call: "SUMPRODUCT(Data!A1:A4,Data!B1:B4)",
        shapes: &[Shape {
            call: "SUMPRODUCT(Data!G1:G4,Data!B1:B4)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "SUMSQ",
        call: "SUMSQ(1,2,3,4)",
        shapes: &[
            Shape {
                call: "SUMSQ(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUMSQ(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "SUMX2MY2",
        call: "SUMX2MY2(Data!A1:A4,Data!B1:B4)",
        shapes: &[Shape {
            call: "SUMX2MY2(Data!G1:G4,Data!B1:B4)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "SUMX2PY2",
        call: "SUMX2PY2(Data!A1:A4,Data!B1:B4)",
        shapes: &[Shape {
            call: "SUMX2PY2(Data!G1:G4,Data!B1:B4)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "SUMXMY2",
        call: "SUMXMY2(Data!A1:A4,Data!B1:B4)",
        shapes: &[Shape {
            call: "SUMXMY2(Data!G1:G4,Data!B1:B4)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "SWITCH",
        call: "SWITCH(2,1,10,2,20,30)",
        shapes: &[
            Shape {
                call: "SWITCH(2,Data!G1,10,2,20,30)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SWITCH(2,1,10,3,30)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "SYD",
        call: "SYD(10000,1000,5,1)",
        shapes: &[
            Shape {
                call: "SYD(Data!G1,1000,5,1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SYD(Data!H1,1000,5,1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "SYD(Data!B1:B4,0,10,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "T",
        call: "T(Data!C1)",
        shapes: &[Shape {
            call: "T(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "T(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TAKE",
        call: "SUM(TAKE(Data!A1:B4,2,1))",
        shapes: &[
            Shape {
                call: "SUM(TAKE(Data!G1,1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(TAKE(Data!A1:B4,2))",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "SUM(TAKE(Data!A1:A4,Data!H1))",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TAKE(Data!A1:A4,2)",
            rows: 2,
            cols: 1,
        }),
    },
    Witness {
        function: "TAN",
        call: "TAN(0)",
        shapes: &[
            Shape {
                call: "TAN(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TAN(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TAN(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TANH",
        call: "TANH(1)",
        shapes: &[
            Shape {
                call: "TANH(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TANH(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TANH(Data!D1:D4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TBILLEQ",
        call: "TBILLEQ(Data!E1,Data!E4,0.05)",
        shapes: &[
            Shape {
                call: "TBILLEQ(Data!G1,Data!E4,0.05)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TBILLEQ(Data!E1,Data!E4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TBILLEQ(Data!E1:E3,Data!E4,0.05)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "TBILLPRICE",
        call: "TBILLPRICE(Data!E1,Data!E4,0.05)",
        shapes: &[
            Shape {
                call: "TBILLPRICE(Data!G1,Data!E4,0.05)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TBILLPRICE(Data!E1,Data!E4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TBILLPRICE(Data!E1:E3,Data!E4,0.05)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "TBILLYIELD",
        call: "TBILLYIELD(Data!E1,Data!E4,99)",
        shapes: &[
            Shape {
                call: "TBILLYIELD(Data!G1,Data!E4,99)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TBILLYIELD(Data!E1,Data!E4,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TBILLYIELD(Data!E1:E3,Data!E4,99)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "TEXT",
        call: "TEXT(1.234,\"0.00\")",
        shapes: &[
            Shape {
                call: "TEXT(Data!G1,\"0.00\")",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TEXT(Data!H1,\"0.00\")",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TEXT(Data!D1:D4,\"0.00\")",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TEXTAFTER",
        call: "TEXTAFTER(Data!K2,\",\",1)",
        shapes: &[
            Shape {
                call: "TEXTAFTER(Data!G1,\",\")",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TEXTAFTER(Data!K2,\",\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "TEXTBEFORE",
        call: "TEXTBEFORE(Data!K2,\",\",1)",
        shapes: &[
            Shape {
                call: "TEXTBEFORE(Data!G1,\",\")",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TEXTBEFORE(Data!K2,\",\")",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "TEXTJOIN",
        call: "TEXTJOIN(\"-\",TRUE,Data!C1:C3)",
        shapes: &[Shape {
            call: "TEXTJOIN(\"-\",TRUE,Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "TEXTSPLIT",
        call: "CONCAT(TEXTSPLIT(\"a,b,c\",\",\"))",
        shapes: &[
            Shape {
                call: "CONCAT(TEXTSPLIT(Data!G1,\",\"))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "CONCAT(TEXTSPLIT(\"a,b;c\",\",\"))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "TEXTSPLIT(\"a,b\",\",\")",
            rows: 1,
            cols: 2,
        }),
    },
    Witness {
        function: "TIME",
        call: "TIME(12,34,56)",
        shapes: &[
            Shape {
                call: "TIME(Data!G1,34,56)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TIME(Data!H1,34,56)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TIME(Data!A1:A4,0,0)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TIMEVALUE",
        call: "TIMEVALUE(\"12:34:56\")",
        shapes: &[Shape {
            call: "TIMEVALUE(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "TIMEVALUE({\"01:00:00\";\"02:00:00\";\"03:00:00\";\"04:00:00\"})",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TOCOL",
        call: "SUM(TOCOL(Data!A1:B2))",
        shapes: &[
            Shape {
                call: "SUM(TOCOL(Data!G1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(TOCOL(Data!A1:B2,1,TRUE))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "TOCOL(Data!I1:J2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TOROW",
        call: "SUM(TOROW(Data!A1:B2))",
        shapes: &[
            Shape {
                call: "SUM(TOROW(Data!G1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(TOROW(Data!A1:B2,1,TRUE))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "TOROW(Data!A1:B2)",
            rows: 1,
            cols: 4,
        }),
    },
    Witness {
        function: "TRANSPOSE",
        call: "SUM(TRANSPOSE(Data!A1:B2))",
        shapes: &[Shape {
            call: "SUM(TRANSPOSE(Data!G1))",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "TRANSPOSE(Data!A1:A4)",
            rows: 1,
            cols: 4,
        }),
    },
    Witness {
        function: "TRIM",
        call: "TRIM(Data!K1)",
        shapes: &[Shape {
            call: "TRIM(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "TRIM(Data!K1:K3)",
            rows: 3,
            cols: 1,
        }),
    },
    Witness {
        function: "TRUE",
        call: "TRUE()",
        shapes: &[],
        array: None,
    },
    Witness {
        function: "TRUNC",
        call: "TRUNC(1.239,2)",
        shapes: &[
            Shape {
                call: "TRUNC(Data!G1,2)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "TRUNC(1.239)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "TRUNC(1.239,Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "TRUNC(Data!D1:D4,1)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "TYPE",
        call: "TYPE(Data!A1)",
        shapes: &[Shape {
            call: "TYPE(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: None,
    },
    Witness {
        function: "UNICHAR",
        call: "UNICHAR(65)",
        shapes: &[Shape {
            call: "UNICHAR(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "UNICHAR(Data!A1:A4+64)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "UNICODE",
        call: "UNICODE(\"A\")",
        shapes: &[Shape {
            call: "UNICODE(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "UNICODE(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "UNIQUE",
        call: "SUM(UNIQUE(Data!A1:A4))",
        shapes: &[
            Shape {
                call: "SUM(UNIQUE(Data!G1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(UNIQUE(Data!A1:A4,FALSE,TRUE))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "UNIQUE(Data!A1:A4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "UPPER",
        call: "UPPER(Data!C1)",
        shapes: &[Shape {
            call: "UPPER(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "UPPER(Data!C1:C4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "VALUE",
        call: "VALUE(\"1234.5\")",
        shapes: &[Shape {
            call: "VALUE(Data!G1)",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "VALUE(TEXT(Data!D1:D4,\"0.00\"))",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "VALUETOTEXT",
        call: "VALUETOTEXT(Data!C1,1)",
        shapes: &[
            Shape {
                call: "VALUETOTEXT(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VALUETOTEXT(Data!C1)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "VAR",
        call: "VAR(1,2,3,4)",
        shapes: &[
            Shape {
                call: "VAR(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VAR(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "VAR.P",
        call: "VAR.P(1,2,3,4)",
        shapes: &[
            Shape {
                call: "VAR.P(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VAR.P(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "VAR.S",
        call: "VAR.S(1,2,3,4)",
        shapes: &[
            Shape {
                call: "VAR.S(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VAR.S(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "VARA",
        call: "VARA(1,2,3,4)",
        shapes: &[
            Shape {
                call: "VARA(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VARA(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "VARP",
        call: "VARP(1,2,3,4)",
        shapes: &[
            Shape {
                call: "VARP(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VARP(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "VARPA",
        call: "VARPA(1,2,3,4)",
        shapes: &[
            Shape {
                call: "VARPA(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VARPA(Data!A1:A4)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "VLOOKUP",
        call: "VLOOKUP(2,Data!I1:J4,2,FALSE)",
        shapes: &[
            Shape {
                call: "VLOOKUP(2,Data!I1:J4,Data!G1,FALSE)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "VLOOKUP(2,Data!I1:J4,2)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "VLOOKUP(2,Data!I1:J4,Data!H1,FALSE)",
                kind: ShapeKind::Text,
            },
        ],
        // An array of column numbers answers the columns it names in the row it finds.
        array: Some(Over {
            call: "VLOOKUP(2,Data!I1:J4,{1,2},FALSE)",
            rows: 1,
            cols: 2,
        }),
    },
    Witness {
        function: "VSTACK",
        call: "SUM(VSTACK(Data!A1:A2,Data!B1:B2))",
        shapes: &[Shape {
            call: "SUM(VSTACK(Data!G1,Data!B1:B2))",
            kind: ShapeKind::Error,
        }],
        array: Some(Over {
            call: "VSTACK(Data!A1:A2,Data!B1:B2)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "WEEKDAY",
        call: "WEEKDAY(Data!E1,2)",
        shapes: &[
            Shape {
                call: "WEEKDAY(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "WEEKDAY(Data!E1)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "WEEKDAY(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "WEEKDAY(Data!E1:E4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "WEEKNUM",
        call: "WEEKNUM(Data!E4,2)",
        shapes: &[
            Shape {
                call: "WEEKNUM(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "WEEKNUM(Data!E4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "WEEKNUM(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "WEEKNUM(Data!E1:E4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "WORKDAY",
        call: "WORKDAY(Data!E1,5,Data!E2)",
        shapes: &[
            Shape {
                call: "WORKDAY(Data!G1,5)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "WORKDAY(Data!E1,5)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "WORKDAY(Data!H1,5)",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "WORKDAY.INTL",
        call: "WORKDAY.INTL(Data!E1,5,11)",
        shapes: &[
            Shape {
                call: "WORKDAY.INTL(Data!G1,5,11)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "WORKDAY.INTL(Data!E1,5)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "WRAPCOLS",
        call: "SUM(WRAPCOLS(Data!A1:A4,2,0))",
        shapes: &[
            Shape {
                call: "SUM(WRAPCOLS(Data!G1,1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(WRAPCOLS(Data!A1:A4,2))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "WRAPCOLS(Data!A1:A4,2)",
            rows: 2,
            cols: 2,
        }),
    },
    Witness {
        function: "WRAPROWS",
        call: "SUM(WRAPROWS(Data!A1:A4,2,0))",
        shapes: &[
            Shape {
                call: "SUM(WRAPROWS(Data!G1,1))",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "SUM(WRAPROWS(Data!A1:A4,2))",
                kind: ShapeKind::Omitted,
            },
        ],
        array: Some(Over {
            call: "WRAPROWS(Data!A1:A4,2)",
            rows: 2,
            cols: 2,
        }),
    },
    Witness {
        function: "XIRR",
        call: "XIRR({-100,30,40,50},{45292,45657,46023,46388},0.1)",
        shapes: &[
            Shape {
                call: "XIRR(Data!G1,{45292,45657,46023,46388})",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "XIRR({-100,30,40,50},{45292,45657,46023,46388})",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "XLOOKUP",
        call: "XLOOKUP(2,Data!I1:I4,Data!J1:J4,\"none\")",
        shapes: &[
            Shape {
                call: "XLOOKUP(2,Data!I1:I4,Data!G1:G4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "XLOOKUP(2,Data!I1:I4,Data!J1:J4)",
                kind: ShapeKind::Omitted,
            },
        ],
        // A return array wider than one column answers the whole row of the value it finds.
        array: Some(Over {
            call: "XLOOKUP(2,Data!I1:I4,Data!I1:J4)",
            rows: 1,
            cols: 2,
        }),
    },
    Witness {
        function: "XMATCH",
        call: "XMATCH(3,Data!A1:A4,0)",
        shapes: &[
            Shape {
                call: "XMATCH(3,Data!A1:A4,Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "XMATCH(3,Data!A1:A4)",
                kind: ShapeKind::Omitted,
            },
        ],
        array: None,
    },
    Witness {
        function: "XNPV",
        call: "XNPV(0.1,{-100,30,40,50},{45292,45657,46023,46388})",
        shapes: &[
            Shape {
                call: "XNPV(Data!G1,{-100,30,40,50},{45292,45657,46023,46388})",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "XNPV(Data!H1,{-100,30,40,50},{45292,45657,46023,46388})",
                kind: ShapeKind::Text,
            },
        ],
        array: None,
    },
    Witness {
        function: "XOR",
        call: "XOR(TRUE,FALSE)",
        shapes: &[
            Shape {
                call: "XOR(Data!G1,TRUE)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "XOR(Data!F1:F2)",
                kind: ShapeKind::Range,
            },
        ],
        array: None,
    },
    Witness {
        function: "YEAR",
        call: "YEAR(Data!E1)",
        shapes: &[
            Shape {
                call: "YEAR(Data!G1)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "YEAR(Data!H1)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "YEAR(Data!E1:E4)",
            rows: 4,
            cols: 1,
        }),
    },
    Witness {
        function: "YEARFRAC",
        call: "YEARFRAC(Data!E1,Data!E4,1)",
        shapes: &[
            Shape {
                call: "YEARFRAC(Data!G1,Data!E4)",
                kind: ShapeKind::Error,
            },
            Shape {
                call: "YEARFRAC(Data!E1,Data!E4)",
                kind: ShapeKind::Omitted,
            },
            Shape {
                call: "YEARFRAC(Data!H1,Data!E4)",
                kind: ShapeKind::Text,
            },
        ],
        array: Some(Over {
            call: "YEARFRAC(Data!E1:E4,Data!E4)",
            rows: 4,
            cols: 1,
        }),
    },
];
