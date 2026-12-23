fn main() {
    let src = std::env::args().nth(1).unwrap();
    for t in sepl_lexer::tokenize(&src).unwrap() {
        println!("{:?}", t);
    }
}
