use super::ask::{include_path, uses};
use super::index::{File, Index, TREYARCH};
use super::lex::{Kind, lex};

#[derive(Clone, Debug, PartialEq)]
pub struct Insert
{
    pub line: usize,
    pub text: String,
    pub from: String,
    pub call: String,
}

fn include_line(text: &str) -> usize
{
    let mut last = None;
    let mut first_code = None;
    let mut in_block = false;
    for (n, line) in text.lines().enumerate()
    {
        let trimmed = line.trim();
        if in_block
        {
            in_block = !trimmed.contains("*/");
            continue;
        }
        if trimmed.starts_with("/*")
        {
            in_block = !trimmed.contains("*/");
            continue;
        }
        if trimmed.starts_with("#include") || trimmed.starts_with("#using ")
        {
            last = Some(n + 1);
        }
        else if first_code.is_none() && !trimmed.is_empty() && !trimmed.starts_with("//")
        {
            first_code = Some(n + 1);
        }
    }
    match (last, first_code)
    {
        (Some(line), _) => line + 1,
        (None, Some(line)) => line,
        (None, None) => text.lines().count() + 1,
    }
}

pub fn include_for(index: &Index, path: &str, text: &str, name: &str) -> Vec<Insert>
{
    let treyarch = TREYARCH.contains(&index.game.as_str());
    let own = super::index::key_of(path);
    let line = include_line(text);
    let low = text.to_lowercase();
    let mut out: Vec<Insert> = Vec::new();
    for symbol in index.named(name)
    {
        if symbol.file.key == own || symbol.func.private
        {
            continue;
        }
        let from = include_path(symbol.file);
        let (directive, call) = match (treyarch, symbol.file.scan.namespace.as_deref())
        {
            (true, Some(space)) => (format!("#using {from};"), format!("{space}::{}", symbol.func.name)),
            (true, None) => (format!("#using {from};"), symbol.func.name.clone()),
            (false, _) => (format!("#include {from};"), symbol.func.name.clone()),
        };
        let named = low.contains(&from.to_lowercase()) || low.contains(&from.replace('\\', "/").to_lowercase());
        if named || out.iter().any(|i| i.text == directive)
        {
            continue;
        }
        out.push(Insert {
            line,
            text: directive,
            from,
            call,
        });
        if out.len() == 3
        {
            break;
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit
{
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

pub fn rename_doubt(index: &Index, target: &File, name: &str, new: &str) -> Option<String>
{
    let plain = !new.is_empty()
        && new.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !new.chars().next().is_some_and(|c| c.is_ascii_digit());
    if !plain
    {
        return Some(format!(
            "{new} is no name for a function: letters, digits and _, not beginning with a digit"
        ));
    }
    if target.dump
    {
        return Some(format!(
            "{name} is the game's own, in {}: only the workspace's scripts are changed",
            target.path
        ));
    }
    if new.eq_ignore_ascii_case(name)
    {
        return Some("that is its name already".to_string());
    }
    if target.scan.funcs.iter().any(|f| f.name.eq_ignore_ascii_case(new))
    {
        return Some(format!("{} already has a function {new}", target.path));
    }
    if !index.builtins_named(new).is_empty()
    {
        return Some(format!("{new} is one of the engine's own functions"));
    }
    None
}

pub fn rename(index: &Index, target: &File, name: &str, read: &dyn Fn(&File) -> Option<String>) -> Vec<Edit>
{
    let mut out: Vec<Edit> = Vec::new();
    if let Some(text) = read(target)
    {
        let all = lex(&text);
        let tokens: Vec<_> = all.iter().filter(|t| t.kind != Kind::Comment).collect();
        for func in target.scan.funcs.iter().filter(|f| f.name.eq_ignore_ascii_case(name))
        {
            let header = tokens.iter().enumerate().find(|(n, t)| {
                t.line + 1 == func.line
                    && t.kind == Kind::Name
                    && t.text(&text).eq_ignore_ascii_case(name)
                    && tokens.get(n + 1).is_some_and(|next| next.is(&text, "("))
            });
            if let Some((_, token)) = header
            {
                out.push(Edit {
                    path: target.path.clone(),
                    line: token.line + 1,
                    col: token.col + 1,
                    len: name.len(),
                });
            }
        }
    }
    for used in uses(index, Some(target), name, false, read)
    {
        let edit = Edit {
            path: used.path,
            line: used.line,
            col: used.col,
            len: name.len(),
        };
        if !out.contains(&edit)
        {
            out.push(edit);
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path).then(a.line.cmp(&b.line)).then(a.col.cmp(&b.col)));
    out
}

pub fn renamed(text: &str, edits: &[&Edit], name: &str, new: &str) -> String
{
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let mut ordered: Vec<&&Edit> = edits.iter().collect();
    ordered.sort_by(|a, b| b.line.cmp(&a.line).then(b.col.cmp(&a.col)));
    for edit in ordered
    {
        let Some(line) = lines.get_mut(edit.line - 1) else { continue };
        let Some((at, _)) = line.char_indices().nth(edit.col - 1)
        else
        {
            continue;
        };
        let end = at + name.len();
        if line.get(at..end).is_some_and(|held| held.eq_ignore_ascii_case(name))
        {
            line.replace_range(at..end, new);
        }
    }
    lines.concat()
}

#[cfg(test)]
mod tests
{
    use super::*;

    const UTILITY: &str = "// helpers\nwaitfor( what )\n{\n    level waittill( what );\n}\n\nprivate hidden()\n{\n}\n";
    const OTHER: &str = "waitfor( what )\n{\n}\n";
    const MAIN: &str = "/*\n  the mode\n*/\n#include maps\\mp\\_other;\n\ninit()\n{\n    waitfor( \"start\" ); // waitfor here\n    thread helper();\n    x = ::waitfor;\n}\n";

    fn index(game: &str) -> Index
    {
        let mut index = Index::new(game);
        index.put("maps/mp/_utility.gsc", UTILITY, false);
        index.put("dump/maps/mp/_other.gsc", OTHER, true);
        index.put("maps/mp/gametypes/war.gsc", MAIN, false);
        index
    }

    #[test]
    fn an_include_is_offered_for_a_function_out_of_reach()
    {
        let index = index("iw8");
        let got = include_for(&index, "maps/mp/gametypes/war.gsc", "init()\n{\n    helper();\n}\n", "waitfor");
        assert_eq!(
            got.iter().map(|i| (i.line, i.text.as_str(), i.call.as_str())).collect::<Vec<_>>(),
            [
                (1, "#include maps\\mp\\_utility;", "waitfor"),
                (1, "#include maps\\mp\\_other;", "waitfor")
            ]
        );
        let got = include_for(&index, "maps/mp/gametypes/war.gsc", MAIN, "waitfor");
        assert_eq!(
            got.iter().map(|i| (i.line, i.text.as_str())).collect::<Vec<_>>(),
            [(5, "#include maps\\mp\\_utility;")]
        );
        assert!(
            include_for(&index, "maps/mp/gametypes/war.gsc", MAIN, "hidden").is_empty()
                && include_for(&index, "x.gsc", "", "nothing").is_empty()
        );
        assert_eq!(
            (
                include_line("// a\n\n/* b\n c */\ninit()\n{\n}\n"),
                include_line("#using a;\n#include b;\n\nx()\n{\n}\n"),
                include_line("")
            ),
            (5, 3, 1)
        );
        let calls = "init()\n{\n    waitfor( \"start\" );\n    hidden();\n}\n";
        let marked = super::super::problems(&index, "maps/mp/gametypes/tdm.gsc", calls);
        assert_eq!(
            marked.iter().map(|p| (p.line, p.code, p.name.as_str())).collect::<Vec<_>>(),
            [
                (3, super::super::problems::OUT_OF_REACH, "waitfor"),
                (4, super::super::problems::UNRESOLVED, "hidden")
            ]
        );
        assert!(marked[0].warn && marked[0].said.contains("maps\\mp\\_utility"));
        let included = format!("#include maps\\mp\\_utility;\n{calls}");
        let mut with_it = self::index("iw8");
        with_it.put("maps/mp/gametypes/tdm.gsc", &included, false);
        assert!(
            super::super::problems(&with_it, "maps/mp/gametypes/tdm.gsc", &included)
                .iter()
                .all(|p| p.code != super::super::problems::OUT_OF_REACH)
        );
        let mut t8 = Index::new("t8");
        t8.put(
            "scripts/core/util.gsc",
            "#namespace util;\nfunction wait_for( what )\n{\n}\n",
            false,
        );
        let got = include_for(&t8, "scripts/zm/mode.gsc", "function init()\n{\n}\n", "wait_for");
        assert_eq!(
            (got[0].text.as_str(), got[0].call.as_str()),
            ("#using scripts\\core\\util;", "util::wait_for")
        );
    }

    #[test]
    fn a_rename_changes_the_header_and_only_the_uses_that_are_this_function()
    {
        let mut index = index("iw8");
        let read = |file: &File| -> Option<String> {
            Some(match file.key.as_str()
            {
                "maps/mp/_utility.gsc" => UTILITY.to_string(),
                "maps/mp/gametypes/war.gsc" => MAIN.to_string(),
                "maps/mp/gametypes/dm.gsc" => "#include maps\\mp\\_utility;\n\ninit()\n{\n    waitfor( \"a\" ); waitfor( \"b\" );\n    maps\\mp\\_utility::waitfor( \"c\" );\n}\n".to_string(),
                _ => OTHER.to_string(),
            })
        };
        index.put(
            "maps/mp/gametypes/dm.gsc",
            &read(&File {
                key: "maps/mp/gametypes/dm.gsc".into(),
                ..File::default()
            })
            .unwrap(),
            false,
        );
        let target = index.file("maps/mp/_utility.gsc").unwrap().clone();
        let edits = rename(&index, &target, "waitfor", &read);
        let places: Vec<(&str, usize, usize)> = edits.iter().map(|e| (e.path.as_str(), e.line, e.col)).collect();
        assert_eq!(
            places,
            [
                ("maps/mp/_utility.gsc", 2, 1),
                ("maps/mp/gametypes/dm.gsc", 5, 5),
                ("maps/mp/gametypes/dm.gsc", 5, 21),
                ("maps/mp/gametypes/dm.gsc", 6, 23)
            ]
        );
        let dm: Vec<&Edit> = edits.iter().filter(|e| e.path.ends_with("dm.gsc")).collect();
        let text = renamed(
            &read(index.file("maps/mp/gametypes/dm.gsc").unwrap()).unwrap(),
            &dm,
            "waitfor",
            "wait_for_event",
        );
        assert!(
            text.contains("    wait_for_event( \"a\" ); wait_for_event( \"b\" );\n    maps\\mp\\_utility::wait_for_event( \"c\" );\n"),
            "{text}"
        );
        assert_eq!(
            renamed(
                "other()\n",
                &[&Edit {
                    path: String::new(),
                    line: 1,
                    col: 1,
                    len: 7
                }],
                "waitfor",
                "x"
            ),
            "other()\n"
        );
        assert!(rename_doubt(&index, &target, "waitfor", "wait_for_event").is_none());
        assert!(
            rename_doubt(&index, &target, "waitfor", "2fast").is_some()
                && rename_doubt(&index, &target, "waitfor", "hidden").unwrap().contains("already has")
        );
        assert!(rename_doubt(&index, &target, "waitfor", "WaitFor").unwrap().contains("already"));
        let dumped = index.file("dump/maps/mp/_other.gsc").unwrap().clone();
        assert!(rename_doubt(&index, &dumped, "waitfor", "x").unwrap().contains("the game's own"));
    }
}
