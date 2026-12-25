//! Lists of settings: the lines of programs that only look like one, and passwords drawn by chance in
//! every writing of one.

use super::*;

/// Lines that read a password from somewhere, or say where one belongs, and hold none.
const PROGRAMS: &[&str] = &[
    // TypeScript and JavaScript.
    "const user = process.env.DB_USER!;\nconst password = process.env.DB_PASSWORD!;\nconst host = process.env.DB_HOST!;\n",
    "const password = process.env.DB_PASSWORD as string;\nconst user = process.env.DB_USER as string;\n",
    "const password = config.password ?? fallback;\nconst port = 1;\n",
    "const password = config?.db?.password;\nconst user = config?.db?.user;\n",
    "var password = opts.password || null;\nvar port = opts.port || 1;\n",
    "const password = req.body.password1;\nconst username = req.body.username;\n",
    "this.password = config.db2.password;\nthis.username = config.db2.username;\n",
    "let password = a.password;let user = a.user;let host = a.h2;",
    "const password = await prompt.ask;\nconst user = 1;\n",
    "const password = await vault.read('db');\nconst user = 1;\n",
    "password = isProd ? prodPassword : testPassword;\nport = 1;\n",
    "const user = env.U; const password = env.P2; const host = 1;",
    // Rust.
    "let password = config::PASSWORD;\nlet port = config::PORT;\n",
    "let password = *password_of_it;\nlet user = *user;\n",
    "let password = args.password.ok_or(Error::Missing)?;\nlet user = args.user;\n",
    "let password = read_password?;\nlet host = read_host?;\n",
    "let password = self.password.0;\nlet user = 1;\n",
    "user = self::USER; password = self::PASSWORD; port = 1;",
    // PHP.
    "$password = Config::DB_PASSWORD;\n$username = Config::DB_USER;\n",
    "$password = $this->config->password;\n$username = $this->u;\n",
    "$password = getenv('P');\n$user = getenv('U');\n",
    "$password = $_POST['password'];\n$username = $_POST['username'];\n",
    // C, C++, C#, Java and Go.
    "std::string password = Settings::instance().password;\nint port = 1;\n",
    "auto password = app::config::password;\nauto port = app::config::port;\n",
    "char *password = conf->password;\nint port = conf->port;\n",
    "password = p ? p : \"\";\n  port = 1;\n",
    "string password = Configuration[\"P\"];\nstring user = Configuration[\"U\"];\n",
    "Password = options.Password!;\nUsername = options.Username!;\n",
    "this.password = password;\nthis.username = username;\n",
    "String password = password2;\nString user = user2;\n",
    "String password = password2; String user = user2;",
    "String password = (String) map.get(k);\nString user = (String) map.get(u);\n",
    "password := cfg.Password; user := cfg.User",
    // Python, SQL, a shell and make.
    "user = u; password = getpass.getpass(); host = h",
    "db = connect(host = h, password = settings.DB2.PASSWORD, user = u)",
    "SET @user = 'x'; SET @password = @given_password_2; SET @host = 1;",
    "HOST=$1 PASSWORD=$2 USER=$3 ./run",
    "DB_USER=${DB_USER:-app} PASSWORD=${PASSWORD:?missing} HOST=x",
    "HOST=x PASSWORD=`cat /run/x` USER=y",
    "HOST=x PASSWORD=$(PASSWORD) USER=y",
    // The places that a text leaves for a value.
    "url: postgres://${U}:${P:-default}@db/x",
    "url: postgres://app:${{ secrets.DB }}@db/x",
    "url = \"postgres://${var.user}:${var.password}@${var.host}/x\"",
    "url: postgres://app:{{ .Values.password }}@db/x",
    "format!(\"postgres://{user}:{password}@{host}/x\")",
    "format!(\"postgres://{}:{}@{}/x\", self.user, self.password2, h)",
    "f\"postgres://{user}:{quote(password)}@{host}/x\"",
    "`postgres://${user}:${encodeURIComponent(password)}@${host}/x`",
    "'postgres://' + user + ':' + password + '@' + host",
    "\"postgres://#{user}:#{password}@#{host}\"",
    "tracing::info!(\"host={host:?} password={password:?}\");",
    "host={host} password={password:>10} user={user}",
    "f\"host={host!r} password={password!r}\"",
    "host={{host}} password={{password}} user={{user}}",
    "Server={{ .Host }};Password={{ .Values.db.password | quote }};Database=x",
    "Server={server};Pwd={given_password_2};Encrypt=yes",
    // One text of a program, a value, and the next text.
    "\"Server=\" + s + \";Password=\" + p.password2 + \";Database=\" + d",
    "\"Server=\" & s & \";Password=\" & p & \";Database=\" & d",
    "\"Server=\" . $s . \";Password=\" . $p . \";Database=\" . $d",
    "\"Server=\" || s || \";Password=\" || password2 || \";Database=\" || d",
    "\"host='\" + h + \"' password='\" + password2 + \"' user='\" + u + \"'\"",
    "\"host=\" + h + \" password=\" + password2 + f\" dbname={d}\"",
    "\"Server=\" + s + \";Password=\" + given[\"password2\"] + \";Database=x\"",
];

#[test]
fn a_program_that_reads_a_password_from_somewhere_holds_none() {
    let changed: Vec<String> = (PROGRAMS.iter())
        .map(|text| (masked(text), text))
        .filter_map(|(now, text)| (now != **text).then_some(now))
        .collect();
    assert_eq!(changed, Vec::<String>::new());
}

/// The signs of which a password is drawn.
const USUAL: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@#$%^&*";

/// Of a thousand passwords drawn by chance, how many still stand in each writing, whole or six signs of them
/// one behind the other. What stands is what the page names: one that begins as a variable does, one with a
/// `(` behind a space, and between braces one of letters and digits alone.
#[test]
fn a_drawn_password_stands_in_no_list_but_for_the_few_that_read_as_a_program() {
    const MANY: usize = 1000;
    const SIGNS: usize = 16;
    for (writing, most) in [
        ("Server=db;User Id=app;Password=<>;Encrypt=true", 20),
        ("Server=db;User Id=app;Password=<>", 20),
        ("Server = db; User Id = app; Password = <>;", 40),
        ("host=db user=app password=<> sslmode=require", 20),
        ("host=db user=app password='<>' sslmode=require", 20),
        ("Server=db;Password=\"<>\";Encrypt=true", 20),
        ("Server=db;Password='<>';Encrypt=true", 20),
        ("Server=db;Pwd={<>};Encrypt=yes", 200),
        ("Server=db;Pwd=<>;Encrypt=yes", 20),
        ("postgres://app:<>@db.example:5432/x", 20),
    ] {
        let all = drawn(USUAL, MANY * SIGNS);
        let mut stand = 0;
        for at in (0..all.len()).step_by(SIGNS) {
            let one = &all[at..at + SIGNS];
            // In an address `#` begins what is no part of its host.
            let one = if writing.contains("://") {
                one.replace('#', "-")
            } else {
                one.to_owned()
            };
            let now = masked(&writing.replace("<>", &one));
            stand += usize::from((0..=SIGNS - 6).any(|at| now.contains(&one[at..at + 6])));
        }
        assert!(
            stand <= most,
            "{stand} of {MANY} stand in {writing}, and {most} may"
        );
    }
}

/// An `&` is a sign of the password where `;` or a space parts the settings, and ends it in a query.
#[test]
fn an_ampersand_ends_a_password_in_a_query_alone() {
    let (one, other) = (letters(9), drawn(HEX, 9));
    let is = looks("connection-string");
    for (came, now) in [
        (
            format!("Server=db;Password={one}&{other};Encrypt=true"),
            format!("Server=db;Password={is};Encrypt=true"),
        ),
        (
            format!("host=db password={one}&{other} dbname=x"),
            format!("host=db password={is} dbname=x"),
        ),
        (
            format!("/x?user=app&password={one}&ssl=true"),
            format!("/x?user=app&password={is}&ssl=true"),
        ),
        (
            format!("sent password={one}&user=app to it"),
            format!("sent password={is}&user=app to it"),
        ),
    ] {
        assert_eq!(masked(&came), now);
    }
}

/// With spaces beside its signs a list is one on one line alone, and by a setting that is no name of a program
/// with words before it.
#[test]
fn a_list_with_spaces_beside_its_signs_stands_on_one_line() {
    let one = format!("{}!", letters(12));
    let is = looks("connection-string");
    for text in [
        "Server = db; Password = <>; Encrypt = true",
        "dsn = \"Server = db; Password = <>;\"",
        "dsn: Server = db; Password = <>",
        "Password = <>; Server = db",
    ] {
        assert_eq!(masked(&text.replace("<>", &one)), text.replace("<>", &is));
    }
    for text in [
        "server = db;\npassword = <>;\nport = 1;",
        "password = <>;\r\nuser = app;",
        "const host = db; const password = <>; const port = 1;",
    ] {
        let text = text.replace("<>", &one);
        assert_eq!(masked(&text), text);
    }
}
