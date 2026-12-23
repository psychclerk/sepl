fn main() {
    let src = std::env::args().nth(1).unwrap();
    match sepl_ast::parse(&src) {
        Ok(p) => println!("{:#?}", p),
        Err(e) => println!("ERR: {}", e),
    }
}
