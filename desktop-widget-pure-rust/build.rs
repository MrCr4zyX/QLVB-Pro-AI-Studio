fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::path::Path::new("icons/icon.ico").exists() && std::path::Path::new("app.rc").exists()
        {
            embed_resource::compile("app.rc", embed_resource::NONE);
        }
    }
}
