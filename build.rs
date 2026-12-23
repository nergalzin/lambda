fn main() {
    glib_build_tools::compile_resources(&["data"], "data/lambda.gresource.xml", "lambda.gresource");
}
