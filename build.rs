fn main() {
    // Das Qt-Backend würde sonst Qt-eigene Knöpfe malen. Der Stil bleibt auf
    // fluent, damit die Oberfläche so aussieht wie entschieden. Ohne Suffix folgt
    // hell/dunkel der Systemeinstellung.
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", config).unwrap();
}
