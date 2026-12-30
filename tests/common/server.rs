//! A small web server that stands for the online services.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

use lambda::online::Services;

pub struct Asked {
    pub path: String,
    pub key: Option<String>,
}

pub struct Server {
    pub address: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Server {
    /// `answer` gets the path and the key, and returns the status and the content. A status of 0
    /// closes the connection.
    pub fn new(
        answer: impl Fn(&str, Option<&str>, &str) -> (u16, Vec<u8>) + Send + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (log, own_address) = (asked.clone(), address.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let Some(Ok(first)) = lines.next() else {
                    continue;
                };
                let path = first.split(' ').nth(1).unwrap().to_owned();
                let mut key = None;
                for line in lines
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                {
                    let (name, value) = line.split_once(':').unwrap();
                    if name.eq_ignore_ascii_case("authorization") {
                        key = Some(value.trim().trim_start_matches("Bearer ").to_owned());
                    }
                }
                let (status, content) = answer(&path, key.as_deref(), &own_address);
                log.lock().unwrap().push(Asked { path, key });
                if status != 0 {
                    let length = content.len();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(&content);
                }
            }
        });
        Self { address, asked }
    }

    pub fn services(&self, cache: &Path) -> Services {
        Services {
            steam: format!("{}/steam", self.address),
            protondb: format!("{}/protondb", self.address),
            protondb_reports: format!("{}/reports", self.address),
            sgdb: format!("{}/sgdb", self.address),
            releases: format!("{}/releases/latest", self.address),
            downloads: format!("{}/files/", self.address),
            ge_proton: format!("{}/ge", self.address),
            ge_downloads: format!("{}/ge-files/", self.address),
            cache: cache.into(),
        }
    }

    /// The paths asked since the last time, with the key when it was sent.
    pub fn asked(&self) -> Vec<Asked> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}
