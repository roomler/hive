//! The server that a live play runs against.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use super::home::Home;
use crate::mock_api::{MockApi, Options, StartError, draw};

/// A server of the API under a live play: the mock server until the daemon exists, and the daemon
/// after.
pub trait Server: Send + Sync {
    /// The address that it serves the API at.
    fn address(&self) -> SocketAddr;

    /// The token of its `api.json`, as text.
    fn token(&self) -> String;

    /// The temporary home that it runs on.
    fn home(&self) -> &Path;
}

/// A server whose log a test makes grow by hand: the mock server. The daemon is no such server,
/// since its log grows by what it ingests.
pub trait Grows: Server {
    /// How many events of its log are released.
    fn released(&self) -> u32;

    /// Releases events up to this count, or up to the end of the log where it is shorter, and
    /// returns when every open stream has them, or was cut off for taking no frame, or after a
    /// bound of the server's own. A smaller count releases nothing, and nothing released is taken
    /// back.
    fn release_to(&self, count: u32);
}

/// The mock server as the server of a live play.
pub struct Mock {
    /// The mock server.
    pub api: MockApi,
    /// Its home.
    pub home: Home,
}

impl Mock {
    /// Starts the mock server on the golden log of the folder `log`, on a home of its own, with a
    /// token that [`draw`] drew and the options that `change` makes of those of [`Options::new`]: a
    /// test holds the log with `hold`, and shortens the times of the stream. The server stops, and
    /// its home goes, when the `Mock` is dropped, in that order.
    pub fn start(log: PathBuf, change: impl FnOnce(&mut Options)) -> Result<Self, StartError> {
        let home = Home::new("mock").map_err(|why| StartError::Io("making the home", why))?;
        let mut options = Options::new(log, home.folder().to_owned(), draw());
        change(&mut options);
        let api = MockApi::start(options)?;
        Ok(Self { api, home })
    }
}

impl Server for Mock {
    fn address(&self) -> SocketAddr {
        self.api.address()
    }

    /// The token as the mock wrote it into its `api.json`.
    fn token(&self) -> String {
        self.api.token().as_str().to_owned()
    }

    fn home(&self) -> &Path {
        self.home.folder()
    }
}

impl Grows for Mock {
    fn released(&self) -> u32 {
        self.api.released()
    }

    /// Releases, and then settles twice. One settle waits at most five quarters of the cut-off of
    /// the mock. A stream whose write began late on a busy machine, after the first quarter of
    /// that wait, is still within its cut-off when the first settle gives up, and the second
    /// waits for it once more; where every stream settled, it returns at once.
    fn release_to(&self, count: u32) {
        self.api.release(count);
        self.api.settle();
        self.api.settle();
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::door::{API_FILE, ApiFile};

    use super::*;
    use crate::golden::format::GoldenLog;
    use crate::mock_api::seed;

    fn on_the_seed_log(hold: bool) -> Mock {
        Mock::start(seed::folder(), |options| options.hold = hold)
            .unwrap_or_else(|why| panic!("the mock starts on the seed log: {why}"))
    }

    #[test]
    fn the_token_of_the_mock_is_the_one_of_its_api_file() {
        let mock = on_the_seed_log(false);
        let text = std::fs::read_to_string(mock.home().join(API_FILE))
            .expect("the mock writes api.json into its home");
        let file: ApiFile = serde_json::from_str(&text).expect("api.json reads");
        assert!(
            file.token.is(&mock.token()),
            "Mock::token gives the token of api.json, as a client of the server reads it"
        );
        assert_eq!(file.port, mock.address().port(), "api.json names its port");
    }

    #[test]
    fn release_to_releases_up_to_the_count_and_never_takes_back() {
        let mock = on_the_seed_log(true);
        let len = GoldenLog::read(&seed::folder())
            .expect("the seed log reads")
            .len();
        assert_eq!(mock.released(), 0, "a held mock releases nothing at first");
        mock.release_to(5);
        assert_eq!(mock.released(), 5);
        mock.release_to(3);
        assert_eq!(mock.released(), 5, "a smaller count releases nothing");
        mock.release_to(u32::MAX);
        assert_eq!(
            mock.released(),
            len,
            "a count past the end releases the log"
        );
    }

    #[test]
    fn the_home_of_the_mock_goes_with_it() {
        let mock = on_the_seed_log(false);
        let home = mock.home().to_owned();
        assert!(home.join(API_FILE).is_file(), "api.json lies in the home");
        drop(mock);
        assert!(!home.exists(), "the home goes when the mock is dropped");
    }
}
