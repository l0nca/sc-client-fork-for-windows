use sc_api_stub::{session::OfflineSession, StubCatalog};
use sc_core::{session::SessionProvider, Catalog, PageRequest};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stub = StubCatalog::from_fixtures()?;
    let request = PageRequest::new(0, 2)?;
    let tracks = stub.tracks(request)?;
    let users = stub.users(request)?;
    let playlists = stub.playlists(request)?;
    let sections: Vec<_> = stub
        .menu()
        .iter()
        .map(|entry| entry.label.as_str())
        .collect();

    let matches = stub.search("ЭХО", request)?;
    println!("SC Client offline smoke (synthetic fixtures)");
    println!("Session: {:?}", OfflineSession.status());
    println!("Synthetic search matches: {}", matches.items.len());
    println!("Menu: {}", sections.join(" | "));
    println!(
        "Tracks on first page: {}; next offset: {:?}",
        tracks.items.len(),
        tracks.next_offset
    );
    println!(
        "Users: {}; playlists: {}",
        users.items.len(),
        playlists.items.len()
    );

    if let Some(offset) = tracks.next_offset {
        let next = stub.tracks(PageRequest::new(offset, request.size())?)?;
        println!(
            "Tracks on next page: {}; next offset: {:?}",
            next.items.len(),
            next.next_offset
        );
    }
    Ok(())
}
