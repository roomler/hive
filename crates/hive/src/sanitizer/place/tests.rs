//! Whose a file is by where it lies, over folders that the test makes. Every name and id is invented.

use std::fs;

use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home as TestHome;

use super::*;

/// The ids of the projects `shop` and `blog`.
const SHOP: u8 = 1;
const BLOG: u8 = 2;

fn id(number: u8) -> ProjectId {
    ProjectId::new(Timestamp::MIN, [number; RANDOM_BYTES])
}

/// A folder with the home of Hive in it, and the work beside that.
struct World {
    _all: TestHome,
    top: PathBuf,
}

impl World {
    fn new(label: &str) -> Self {
        let all = TestHome::new(label).expect("a folder of the test");
        fs::create_dir_all(all.folder().join("hive")).expect("the home of Hive");
        let top = folder_there(all.folder()).expect("it is there");
        Self {
            _all: all,
            top: PathBuf::from(top.as_str()),
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        (path.split('/')).fold(self.top.clone(), |at, name| at.join(name))
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.at(path);
        fs::create_dir_all(file.parent().expect("a folder")).expect("the folders");
        fs::write(file, text).expect("a file");
    }

    /// The folder `path` says of itself that it is the project `name` of `number`.
    fn declares(&self, path: &str, (name, number): (&str, u8)) {
        let text = format!("id = \"{}\"\nname = \"{name}\"\n", id(number));
        self.write(&format!("{path}/.hive/project.toml"), &text);
    }

    /// The home lists the folder `path` for the project `name` of `number`.
    fn lists(&self, path: &str, (name, number): (&str, u8)) {
        fs::create_dir_all(self.at(path)).expect("a folder");
        let text = format!(
            "id = \"{}\"\n\n[[workspace]]\npath = '{}'\n",
            id(number),
            self.at(path).display()
        );
        self.write(&format!("hive/projects/{name}/project.toml"), &text);
    }

    /// The top of a checkout, as git makes one.
    fn is_a_checkout(&self, path: &str) {
        self.write(&format!("{path}/.git/HEAD"), "ref: refs/heads/main\n");
        for folder in ["objects", "refs"] {
            fs::create_dir_all(self.at(&format!("{path}/.git/{folder}"))).expect("a folder");
        }
    }

    /// What is said of the file at `path` for the project of `number`.
    fn says(&self, path: &str, number: u8) -> Given {
        self.write(path, "PORT=1\n");
        let ids = Home {
            node: NodeId::new(Timestamp::MIN, [0x11; RANDOM_BYTES]),
            person: PersonId::new(Timestamp::MIN, [0x12; RANDOM_BYTES]),
            unfiled: ProjectId::new(Timestamp::MIN, [0x13; RANDOM_BYTES]),
        };
        let whole = self.at(path);
        let whole = whole.to_str().expect("a text").parse().expect("a path");
        given((&self.at("hive"), ids), None, &whole, id(number))
    }
}

/// A checkout that says which project it is has its files for the sessions of that one, and a file in a folder of no project
/// is for none.
#[test]
fn a_file_is_for_the_sessions_of_the_project_of_its_folder() {
    let world = World::new("place-own");
    world.is_a_checkout("work/shop");
    world.declares("work/shop", ("shop", SHOP));
    for file in ["work/shop/.env", "work/shop/app/.env.test"] {
        assert_eq!(world.says(file, SHOP), Given::There, "{file}");
        let shop = Given::OfAnother("shop".to_owned());
        assert_eq!(world.says(file, BLOG), shop, "{file}");
    }
    world.is_a_checkout("work/plain");
    assert_eq!(world.says("work/plain/.env", SHOP), Given::OfNone);
    assert_eq!(world.says("work/.env", SHOP), Given::OfNone);
}

/// A folder that the home lists for a project is of that one, whatever a project file in it says, as a session there is filed
/// (docs/concepts/project.md).
#[test]
fn a_folder_that_the_home_lists_is_of_the_project_of_the_home() {
    let world = World::new("place-listed");
    world.declares("work/one", ("blog", BLOG));
    assert_eq!(world.says("work/one/.env", BLOG), Given::There);
    world.lists("work/one", ("shop", SHOP));
    assert_eq!(world.says("work/one/.env", SHOP), Given::There);
    let shop = Given::OfAnother("shop".to_owned());
    assert_eq!(world.says("work/one/.env", BLOG), shop);
}

/// A listed folder needs no project file, in a checkout and beside one.
#[test]
fn a_listed_folder_without_a_project_file_is_of_its_project() {
    for is_a_checkout in [false, true] {
        let world = World::new("place-bare");
        world.lists("work/one", ("shop", SHOP));
        if is_a_checkout {
            world.is_a_checkout("work/one");
        }
        assert_eq!(world.says("work/one/.env", SHOP), Given::There);
        assert_eq!(
            world.says("work/one/.env", BLOG),
            Given::OfAnother("shop".to_owned())
        );
    }
}

/// A checkout that says of no project that it is one is of the project of the folder around it, as a session there is. Only a
/// session that is started in that checkout is given its files, and none that is started in the listed folder.
#[test]
fn a_file_in_a_checkout_below_a_listed_folder_is_given_to_the_sessions_there() {
    let world = World::new("place-around");
    world.lists("work/all", ("shop", SHOP));
    world.is_a_checkout("work/all/plain");
    assert_eq!(world.says("work/all/plain/app/.env", SHOP), Given::There);
    let shop = Given::OfAnother("shop".to_owned());
    assert_eq!(world.says("work/all/plain/app/.env", BLOG), shop);
}

/// A session can be started in a folder of the project beside the file, in the same checkout.
#[test]
fn a_file_beside_a_listed_folder_of_its_checkout_is_given() {
    let world = World::new("place-beside");
    world.is_a_checkout("work/all");
    world.declares("work/all", ("blog", BLOG));
    world.lists("work/all/apps/shop", ("shop", SHOP));
    assert_eq!(world.says("work/all/.env", SHOP), Given::There);
    // From another checkout it is not.
    world.is_a_checkout("work/other");
    world.declares("work/other", ("blog", BLOG));
    let blog = Given::OfAnother("blog".to_owned());
    assert_eq!(world.says("work/other/.env", SHOP), blog);
}

/// A listed folder that is not there, as on a drive that is away, gives the file to nobody now. The refusal can name it, and
/// it changes nothing where another folder gives the file.
#[test]
fn a_listed_folder_that_gives_no_answer_is_named() {
    let world = World::new("place-away");
    world.is_a_checkout("work/blog");
    world.declares("work/blog", ("blog", BLOG));
    world.lists("work/away", ("shop", SHOP));
    fs::remove_dir(world.at("work/away")).expect("it goes");
    let away = |then: Given| Given::Away {
        folder: world.at("work/away").display().to_string(),
        then: Box::new(then),
    };
    let blog = Given::OfAnother("blog".to_owned());
    assert_eq!(world.says("work/blog/.env", SHOP), away(blog));
    assert_eq!(world.says("work/.env", SHOP), away(Given::OfNone));
    assert_eq!(world.says("work/blog/.env", BLOG), Given::There);
}

/// The door gives nothing across the top of a project below the one of the checkout, so nor is it promised.
#[test]
fn a_project_below_the_top_of_its_checkout_is_cut_off() {
    let world = World::new("place-below");
    world.is_a_checkout("work/all");
    world.declares("work/all", ("blog", BLOG));
    let below = format!(
        "id = \"{}\"\nname = \"shop\"\nparent = \"blog\"\n",
        id(SHOP)
    );
    world.write("work/all/shop/.hive/project.toml", &below);
    assert_eq!(world.says("work/all/shop/.env", SHOP), Given::CutOff);
    assert_eq!(world.says("work/all/.env", BLOG), Given::There);
}

/// Where a project file does not load, the daemon can know more than the files say now, so nobody says no by them. What
/// is certain all the same is said.
#[test]
fn a_project_file_that_does_not_load_decides_nothing() {
    let world = World::new("place-broken");
    world.write("work/one/.hive/project.toml", "id = 7\n");
    assert_eq!(world.says("work/one/.env", SHOP), Given::Unsaid);
    world.lists("work/two", ("shop", SHOP));
    world.write("work/two/.hive/project.toml", "id = 7\n");
    assert_eq!(world.says("work/two/.env", SHOP), Given::There);
}
