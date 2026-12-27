//! What the MathML alone says of an equation, without the Office Math markup beside it.

use bo_math::mathml::{from_mathml, to_mathml};
use bo_math::{from_omml, to_linear, to_omml, unicode_math};

#[test]
fn the_mathml_alone_says_the_equation() {
    for l in [
        "x=(-b±√(b^2-4ac))/2a",
        "∑_(i=1)^n▒i^2",
        "∫_0^1▒f",
        "a_1^2+(x+y)",
    ] {
        let zone = to_omml(&unicode_math::parse(l));
        let doc = to_mathml(&zone).unwrap();
        let head = doc.split_once("<annotation").unwrap().0;
        let back = from_mathml(format!("{head}</semantics></math>").as_bytes()).unwrap();
        assert_eq!(
            to_linear(&from_omml(&back).unwrap()),
            to_linear(&from_omml(&zone).unwrap()),
            "{l}"
        );
    }
}

#[test]
fn elements_without_their_arguments_are_read() {
    for t in [
        "msub",
        "msup",
        "msubsup",
        "mfrac",
        "munderover",
        "mroot",
        "mover",
        "mtable",
        "mmultiscripts",
    ] {
        let x = format!("<math><{t}/><mi>x</mi></math>");
        assert!(from_mathml(x.as_bytes()).unwrap().contains('x'), "{t}");
    }
}
