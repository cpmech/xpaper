//! Assembling a paper: a template plus an ordered list of sections.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::builder::{self, Assembled, BuildOptions};
use crate::config::{Affiliation, Author, Citations, Config};
use crate::discover::Section;
use crate::layout;
use crate::publishers::Profile;
use crate::template;

/// Assemble `paper.tex` and every section `.tex` file.
pub fn build(
    root: &Path,
    config: &Config,
    build_dir: &Path,
    options: &BuildOptions,
    sections: &[Section],
    appendices: &[Section],
) -> Result<Assembled> {
    let (name, profile) = config.journal(options.journal.as_deref())?;
    println!("  journal: {name}");

    builder::copy_assets(root, config, build_dir, options.local_bib)?;
    copy_journal_assets(build_dir, &profile)?;

    let mut values = metadata(root, config, &name, &profile)?;

    // The draft and list-spacing toggles become preamble fragments.
    values.extend(builder::fragments(options));
    adjust_linenumbers(&name, config, &mut values, options);
    if profile.single_file_submission {
        insert_inlined_preamble_assets(build_dir, &mut values)?;
    }

    let mut paper = template::render(profile.template, &values)?;
    let figures_name = if profile.single_file_submission {
        ""
    } else {
        layout::FIGURES
    };

    // --- the sections ---
    for section in sections {
        println!("  {}", section.markdown.display());
        let tex = builder::build_section(
            root,
            config,
            options,
            build_dir,
            &section.markdown,
            &section.tex_name,
            root,
            figures_name,
        )?;
        paper.push('\n');
        append_section(
            &mut paper,
            &tex,
            &section.tex_name,
            profile.single_file_submission,
        )?;
    }

    // --- backmatter / declarations before appendices (e.g. Springer Nature) ---
    if !profile.before_appendices.is_empty() {
        paper.push('\n');
        paper.push_str(&template::render(profile.before_appendices, &values)?);
    }

    // --- the appendices ---
    if !appendices.is_empty() {
        let environment = profile.appendix_environment;
        paper.push('\n');
        paper.push_str(&format!(r"\begin{{{environment}}}"));

        for appendix in appendices {
            println!("  {}", appendix.markdown.display());
            let tex = builder::build_section(
                root,
                config,
                options,
                build_dir,
                &appendix.markdown,
                &appendix.tex_name,
                root,
                figures_name,
            )?;

            // Label the sections as appendices so that cleveref prints
            // "Appendix A" rather than "Section A".
            as_appendix(&tex)?;

            paper.push('\n');
            append_section(
                &mut paper,
                &tex,
                &appendix.tex_name,
                profile.single_file_submission,
            )?;
        }

        paper.push('\n');
        paper.push_str(&format!(r"\end{{{environment}}}"));
    }

    // --- the bibliography ---
    //
    // The stem is always `references`: `xpaper` stages that file into every
    // build directory. Whether a `\bibliography` line is needed follows the
    // preamble: biblatex uses `\printbibliography`, while natbib/plain BibTeX
    // uses `\bibliography{references}`.
    let biblatex =
        Citations::from_preamble(&builder::preamble(config, root, options)) == Citations::Biblatex;
    if !profile.before_bibliography.is_empty() {
        paper.push('\n');
        paper.push_str(&template::render(profile.before_bibliography, &values)?);
    }
    if !biblatex {
        paper.push('\n');
        paper.push_str(r"\bibliography{references}");
    }
    if !profile.after_bibliography.is_empty() {
        paper.push('\n');
        paper.push_str(&template::render(profile.after_bibliography, &values)?);
    }
    paper.push('\n');
    paper.push_str(r"\end{document}");

    ensure_single_file_submission(&paper, profile.single_file_submission, &name)?;

    let path = build_dir.join(config.tex_name());
    std::fs::write(&path, paper).with_context(|| format!("cannot write {}", path.display()))?;

    Ok(Assembled {
        tex: path,
        bibtex: !biblatex,
        output: None,
    })
}

/// The paper's template variables, built from `xpaper.toml` and optional `macros.tex`.
fn metadata(
    root: &Path,
    config: &Config,
    journal: &str,
    profile: &Profile,
) -> Result<BTreeMap<String, String>> {
    let project = &config.project;

    if project.title.is_empty() {
        bail!("a paper needs a title: [project] title is not set");
    }
    if config.authors.is_empty() {
        bail!("a paper needs at least one author: add [[authors]] to xpaper.toml");
    }

    // A paper's title is one line; multiple entries are joined with a space.
    let title = project.title.join(" ");
    let title_caps = title.to_uppercase();

    let mut values = BTreeMap::new();
    values.insert("title".to_string(), title);
    values.insert("title-caps".to_string(), title_caps.clone());
    for (name, value) in [
        ("short-title", project.short_title.as_deref()),
        ("abstract", project.abstract_text.as_deref()),
    ] {
        values.insert(
            name.to_string(),
            value.unwrap_or_default().trim().to_string(),
        );
    }
    values.insert("keywords".to_string(), project.keywords.join(", "));
    values.insert(
        "keywords-semicolon".to_string(),
        project.keywords.join("; "),
    );
    values.insert(
        "keywords-middot".to_string(),
        project.keywords.join(r" \textperiodcentered\ "),
    );

    values.insert(
        "macros".to_string(),
        macros_fragment(root, profile.single_file_submission)?,
    );

    populate_author_variables(
        journal,
        &config.authors,
        &config.affiliations,
        &title_caps,
        &mut values,
    );

    let year = config
        .paper
        .year
        .or(config.project.year)
        .unwrap_or_else(crate::config::default_year);
    if !(1900..=9999).contains(&year) {
        bail!("invalid year {year}; expected a four-digit year in 1900..=9999");
    }
    values.insert("year".to_string(), year.to_string());

    let mdpi_journal = config
        .paper
        .mdpi_journal
        .as_deref()
        .unwrap_or("applsci")
        .trim();
    values.insert("mdpi-journal".to_string(), mdpi_journal.to_string());

    let mdpi_status = config
        .paper
        .mdpi_status
        .as_deref()
        .unwrap_or("submit")
        .trim();
    if !matches!(mdpi_status, "submit" | "accept") {
        bail!("invalid [paper] mdpi-status {mdpi_status:?}; expected \"submit\" or \"accept\"");
    }
    values.insert("mdpi-status".to_string(), mdpi_status.to_string());

    let springer_style = config
        .paper
        .springer_style
        .as_deref()
        .unwrap_or("sn-mathphys-num")
        .trim();
    if springer_style.is_empty() {
        bail!("invalid [paper] springer-style: value cannot be empty");
    }
    values.insert("springer-style".to_string(), springer_style.to_string());
    let springer_journal = config
        .paper
        .springer_journal
        .as_deref()
        .unwrap_or("Computational Mechanics")
        .trim();
    values.insert(
        "springer-journal".to_string(),
        if springer_journal.is_empty() {
            "Computational Mechanics".to_string()
        } else {
            springer_journal.to_string()
        },
    );
    values.insert(
        "springer-class-options".to_string(),
        format_springer_class_options(&config.paper.springer_options, false),
    );

    values.insert(
        "funding".to_string(),
        escape_backmatter(
            config
                .paper
                .funding
                .as_deref()
                .unwrap_or("This research received no external funding.")
                .trim(),
        ),
    );
    values.insert(
        "data-availability".to_string(),
        escape_backmatter(
            config
                .paper
                .data_availability
                .as_deref()
                .unwrap_or("Data are contained within the article.")
                .trim(),
        ),
    );
    values.insert(
        "code-availability".to_string(),
        escape_backmatter(
            config
                .paper
                .code_availability
                .as_deref()
                .unwrap_or("Not applicable.")
                .trim(),
        ),
    );
    values.insert(
        "author-contributions".to_string(),
        escape_backmatter(
            config
                .paper
                .author_contributions
                .as_deref()
                .unwrap_or(
                    "The author conceived the study, implemented the software, performed the analysis, and wrote the manuscript.",
                )
                .trim(),
        ),
    );
    values.insert(
        "ethics-approval".to_string(),
        escape_backmatter(
            config
                .paper
                .ethics_approval
                .as_deref()
                .unwrap_or("Not applicable.")
                .trim(),
        ),
    );
    values.insert(
        "conflicts-of-interest".to_string(),
        escape_backmatter(
            config
                .paper
                .conflicts_of_interest
                .as_deref()
                .unwrap_or("The author declares no conflicts of interest.")
                .trim(),
        ),
    );

    Ok(values)
}

fn macros_fragment(root: &Path, inline: bool) -> Result<String> {
    let path = root.join(layout::MACROS);
    if !path.is_file() {
        return Ok(String::new());
    }

    if inline {
        let contents = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let trimmed = contents.trim();
        if trimmed.is_empty() {
            Ok(String::new())
        } else {
            Ok(format!("\n{trimmed}"))
        }
    } else {
        Ok(format!("\n\\input{{{}}}", layout::MACROS))
    }
}

fn populate_author_variables(
    journal: &str,
    authors: &[Author],
    affiliations: &[Affiliation],
    title_caps: &str,
    values: &mut BTreeMap<String, String>,
) {
    let short_authors = authors
        .iter()
        .map(Author::short_space)
        .collect::<Vec<_>>()
        .join(", ");
    values.insert("short-authors".to_string(), short_authors);

    let mdpi_mode = if authors.len() == 1 {
        "oneauthor"
    } else {
        "moreauthors"
    };
    values.insert("mdpi-author-mode".to_string(), mdpi_mode.to_string());

    let wiley_cites = authors
        .iter()
        .map(|a| format!("\\author{{{}}}", a.short_space()))
        .collect::<Vec<_>>()
        .join(", ");
    values.insert("wiley-citation-authors".to_string(), wiley_cites);

    let block = match journal {
        "elsevier" => render_elsevier_authors(authors, affiliations),
        "mdpi" => render_mdpi_authors(authors, affiliations),
        "springer" => render_springer_authors(authors, affiliations),
        "springer-final" => render_springer_final_authors(authors),
        "wiley" => render_wiley_authors(authors, affiliations, title_caps),
        _ => String::new(),
    };
    values.insert("authors-block".to_string(), block);

    let firstpage_affs = if journal == "springer-final" {
        render_springer_final_affiliations(authors, affiliations)
    } else {
        String::new()
    };
    values.insert("firstpage-affiliations".to_string(), firstpage_affs);
}

fn format_aff_ids(ids: &[usize]) -> String {
    ids.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn render_elsevier_authors(authors: &[Author], affiliations: &[Affiliation]) -> String {
    let mut lines = Vec::new();
    let mut any_corresponding = false;

    for author in authors {
        let aff = if author.affiliations.is_empty() {
            String::new()
        } else {
            format!("[{}]", format_aff_ids(&author.affiliations))
        };
        let orcid = author
            .orcid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|o| format!("[orcid={o}]"))
            .unwrap_or_default();
        lines.push(format!("\\author{aff}{{{}}}{orcid}", author.name));

        if author.corresponding {
            any_corresponding = true;
            lines.push("\\cormark[1]".to_string());
        }
        if let Some(email) = author
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            lines.push(format!("\\ead{{{email}}}"));
        }
    }

    for aff in affiliations {
        let mut fields = Vec::new();
        fields.push(format!("organization={{{}}}", aff.organization));
        if let Some(dept) = aff.department.as_deref().filter(|s| !s.is_empty()) {
            fields.push(format!("addressline={{{dept}}}"));
        }
        if let Some(city) = aff.city.as_deref().filter(|s| !s.is_empty()) {
            fields.push(format!("city={{{city}}}"));
        }
        if let Some(state) = aff.state.as_deref().filter(|s| !s.is_empty()) {
            fields.push(format!("state={{{state}}}"));
        }
        if let Some(country) = aff.country.as_deref().filter(|s| !s.is_empty()) {
            fields.push(format!("country={{{country}}}"));
        }
        let body = fields.join(",\n            ");
        lines.push(format!("\\affiliation[{}]{{{body}}}", aff.id));
    }

    if any_corresponding {
        lines.push("\\cortext[1]{Corresponding author}".to_string());
    }

    lines.join("\n")
}

fn orcid_suffix(idx: usize) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    if idx < LETTERS.len() {
        (LETTERS[idx] as char).to_string()
    } else {
        format!(
            "{}{}",
            LETTERS[(idx / LETTERS.len()) - 1] as char,
            LETTERS[idx % LETTERS.len()] as char
        )
    }
}

fn format_mdpi_address(aff: &Affiliation) -> String {
    let mut parts = Vec::new();
    if let Some(dept) = aff.department.as_deref().filter(|s| !s.is_empty()) {
        parts.push(dept.to_string());
    }
    if !aff.organization.is_empty() {
        parts.push(aff.organization.clone());
    }
    if let Some(city) = aff.city.as_deref().filter(|s| !s.is_empty()) {
        parts.push(city.to_string());
    }
    let state_postcode = match (
        aff.state.as_deref().filter(|s| !s.is_empty()),
        aff.postcode.as_deref().filter(|s| !s.is_empty()),
    ) {
        (Some(st), Some(pc)) => Some(format!("{st} {pc}")),
        (Some(st), None) => Some(st.to_string()),
        (None, Some(pc)) => Some(pc.to_string()),
        (None, None) => None,
    };
    if let Some(sp) = state_postcode {
        parts.push(sp);
    }
    if let Some(country) = aff.country.as_deref().filter(|s| !s.is_empty()) {
        parts.push(country.to_string());
    }
    parts.join(", ")
}

fn render_mdpi_authors(authors: &[Author], affiliations: &[Affiliation]) -> String {
    let mut lines = Vec::new();
    let multi = authors.len() > 1;
    let mut author_displays = Vec::new();
    let mut author_names = Vec::new();
    let mut author_citations = Vec::new();
    let mut corres = Vec::new();

    for (idx, author) in authors.iter().enumerate() {
        let mut orcid_call = String::new();
        if let Some(orcid) = author
            .orcid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let tag = orcid_suffix(idx);
            lines.push(format!("\\newcommand{{\\orcidauthor{tag}}}{{{orcid}}}"));
            orcid_call = format!("\\orcid{tag}{{}}");
        }

        let mut sup_parts: Vec<String> = author.affiliations.iter().map(usize::to_string).collect();
        if multi && author.corresponding {
            sup_parts.push("*".to_string());
        }
        let sup = if sup_parts.is_empty() {
            String::new()
        } else {
            format!(" $^{{{}}}$", sup_parts.join(","))
        };

        author_displays.push(format!("{}{sup}{orcid_call}", author.name));
        author_names.push(author.name.clone());
        author_citations.push(author.short_comma());

        if multi
            && author.corresponding
            && let Some(email) = author
                .email
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            corres.push(format!("{email} ({})", author.short_space()));
        }
    }

    let joined_authors = match author_displays.len() {
        0 => String::new(),
        1 => author_displays[0].clone(),
        2 => format!("{} and {}", author_displays[0], author_displays[1]),
        _ => {
            let last = author_displays.len() - 1;
            format!(
                "{} and {}",
                author_displays[..last].join(", "),
                author_displays[last]
            )
        }
    };
    lines.push(format!("\\Author{{{joined_authors}}}"));
    lines.push(format!("\\AuthorNames{{{}}}", author_names.join(", ")));
    lines.push(format!(
        "\\AuthorCitation{{{}}}",
        author_citations.join("; ")
    ));

    let single_author_email = if !multi {
        authors[0]
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    } else {
        None
    };

    for (idx, aff) in affiliations.iter().enumerate() {
        let mut addr = format_mdpi_address(aff);
        if idx == 0
            && let Some(email) = single_author_email
        {
            addr.push_str(&format!("; {email}"));
        }
        lines.push(format!("\\address{{$^{{{}}}$ \\quad {addr}}}", aff.id));
    }

    if !corres.is_empty() {
        lines.push(format!("\\corres{{Correspondence: {}}}", corres.join("; ")));
    }

    lines.join("\n")
}

fn render_springer_authors(authors: &[Author], affiliations: &[Affiliation]) -> String {
    let mut author_lines = Vec::new();
    let mut corresponding_affs = BTreeSet::new();

    for author in authors {
        if author.corresponding {
            for id in &author.affiliations {
                corresponding_affs.insert(*id);
            }
        }
        let macro_name = if author.corresponding {
            "\\author*"
        } else {
            "\\author"
        };
        let aff = if author.affiliations.is_empty() {
            String::new()
        } else {
            format!("[{}]", format_aff_ids(&author.affiliations))
        };
        let (given, surname) = author.split_name();
        let name_tex = if given.is_empty() {
            format!("\\sur{{{surname}}}")
        } else {
            format!("\\fnm{{{given}}} \\sur{{{surname}}}")
        };
        let email = author
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|e| format!("\\email{{{e}}}"))
            .unwrap_or_default();
        author_lines.push(format!("{macro_name}{aff}{{{name_tex}}}{email}"));
    }

    let mut aff_lines = Vec::new();
    for aff in affiliations {
        let macro_name = if corresponding_affs.contains(&aff.id) {
            "\\affil*"
        } else {
            "\\affil"
        };
        let mut parts = Vec::new();
        if let Some(dept) = aff.department.as_deref().filter(|s| !s.is_empty()) {
            parts.push(format!("\\orgdiv{{{dept}}}"));
        }
        if !aff.organization.is_empty() {
            parts.push(format!("\\orgname{{{}}}", aff.organization));
        }

        let mut org_addr = Vec::new();
        if let Some(city) = aff.city.as_deref().filter(|s| !s.is_empty()) {
            org_addr.push(format!("\\city{{{city}}}"));
        }
        if let Some(postcode) = aff.postcode.as_deref().filter(|s| !s.is_empty()) {
            org_addr.push(format!("\\postcode{{{postcode}}}"));
        }
        if let Some(state) = aff.state.as_deref().filter(|s| !s.is_empty()) {
            org_addr.push(format!("\\state{{{state}}}"));
        }
        if let Some(country) = aff.country.as_deref().filter(|s| !s.is_empty()) {
            org_addr.push(format!("\\country{{{country}}}"));
        }
        if !org_addr.is_empty() {
            parts.push(format!("\\orgaddress{{{}}}", org_addr.join(", ")));
        }

        aff_lines.push(format!("{macro_name}[{}]{{{}}}", aff.id, parts.join(", ")));
    }

    let mut blocks = Vec::new();
    if !author_lines.is_empty() {
        blocks.push(author_lines.join("\n"));
    }
    if !aff_lines.is_empty() {
        blocks.push(aff_lines.join("\n"));
    }
    blocks.join("\n\n")
}

fn render_springer_final_authors(authors: &[Author]) -> String {
    let mut parts = Vec::new();
    for author in authors {
        let mut entry = author.name.clone();
        if !author.affiliations.is_empty() {
            entry.push_str(&format!(
                "\\textsuperscript{{{}}}",
                format_aff_ids(&author.affiliations)
            ));
        }
        if let Some(orcid) = author
            .orcid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            entry.push_str(&format!("\\,\\orcidlink{{{orcid}}}"));
        }
        parts.push(entry);
    }
    parts.join(r" \textperiodcentered\ ")
}

fn render_springer_final_affiliations(authors: &[Author], affiliations: &[Affiliation]) -> String {
    let mut blocks = Vec::new();

    let corr_authors: Vec<&Author> = {
        let marked: Vec<&Author> = authors.iter().filter(|a| a.corresponding).collect();
        if marked.is_empty() {
            authors.iter().take(1).collect()
        } else {
            marked
        }
    };

    for (idx, author) in corr_authors.iter().enumerate() {
        let prefix = if idx == 0 {
            r"\makebox[1.4em][l]{\springerEnvelope}"
        } else {
            r"\makebox[1.4em][l]{}"
        };
        let mut block = format!(
            "\\noindent\\hangindent=1.4em\\hangafter=1{prefix}{}",
            author.name
        );
        if let Some(email) = author
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let _ = write!(block, "\\\\\\makebox[1.4em][l]{{}}\\nolinkurl{{{email}}}");
        }
        blocks.push(block);
    }

    for aff in affiliations {
        let addr = format_mdpi_address(aff);
        blocks.push(format!(
            "\\noindent\\hangindent=1.4em\\hangafter=1\\makebox[1.4em][l]{{\\textsuperscript{{{}}}}}{addr}",
            aff.id
        ));
    }

    if blocks.is_empty() {
        String::new()
    } else {
        format!(
            "{{\\begin{{NoHyper}}\\renewcommand{{\\thefootnote}}{{}}\\footnotetext{{\\footnotesize\\raggedright\n{}\n\\par}}\\end{{NoHyper}}}}\n",
            blocks.join("\\par\\vspace{3pt}\n")
        )
    }
}

fn render_wiley_authors(
    authors: &[Author],
    affiliations: &[Affiliation],
    title_caps: &str,
) -> String {
    let mut lines = Vec::new();
    let mut marks = Vec::new();

    for author in authors {
        let aff = if author.affiliations.is_empty() {
            String::new()
        } else {
            format!("[{}]", format_aff_ids(&author.affiliations))
        };
        lines.push(format!("\\author{aff}{{{}}}", author.name));
        if let Some(orcid) = author
            .orcid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            lines.push(format!(
                "\\orcid[{orcid}]{{{}}}{{https://orcid.org/{orcid}}}",
                author.name
            ));
        }
        marks.push(author.short_space().to_uppercase());
    }

    lines.push(format!("\\authormark{{{}}}", marks.join(", ")));
    lines.push(format!("\\titlemark{{{title_caps}}}"));

    let aff_map: HashMap<usize, &Affiliation> =
        affiliations.iter().map(|aff| (aff.id, aff)).collect();

    for aff in affiliations {
        let mut parts = Vec::new();
        if let Some(dept) = aff.department.as_deref().filter(|s| !s.is_empty()) {
            parts.push(format!("\\orgdiv{{{dept}}}"));
        }
        if !aff.organization.is_empty() {
            parts.push(format!("\\orgname{{{}}}", aff.organization));
        }

        let mut org_addr = Vec::new();
        if let Some(state) = aff.state.as_deref().filter(|s| !s.is_empty()) {
            org_addr.push(format!("\\state{{{state}}}"));
        }
        if let Some(country) = aff.country.as_deref().filter(|s| !s.is_empty()) {
            org_addr.push(format!("\\country{{{country}}}"));
        }
        if !org_addr.is_empty() {
            parts.push(format!("\\orgaddress{{{}}}", org_addr.join(", ")));
        }

        lines.push(format!("\\address[{}]{{{}}}", aff.id, parts.join(", ")));
    }

    let corr_authors: Vec<&Author> = {
        let marked: Vec<&Author> = authors.iter().filter(|a| a.corresponding).collect();
        if marked.is_empty() {
            authors.iter().take(1).collect()
        } else {
            marked
        }
    };

    let mut corres_entries = Vec::new();
    for author in corr_authors {
        let mut entry = author.name.clone();
        if let Some(aff) = author
            .affiliations
            .first()
            .and_then(|id| aff_map.get(id))
            .copied()
            .or_else(|| affiliations.first())
        {
            let mut loc = Vec::new();
            if let Some(dept) = aff.department.as_deref().filter(|s| !s.is_empty()) {
                loc.push(dept.to_string());
            }
            if !aff.organization.is_empty() {
                loc.push(aff.organization.clone());
            }
            if let Some(city) = aff.city.as_deref().filter(|s| !s.is_empty()) {
                loc.push(city.to_string());
            }
            if let Some(state) = aff.state.as_deref().filter(|s| !s.is_empty()) {
                loc.push(state.to_string());
            }
            if let Some(country) = aff.country.as_deref().filter(|s| !s.is_empty()) {
                loc.push(country.to_string());
            }
            if !loc.is_empty() {
                let _ = write!(entry, ", {}", loc.join(", "));
            }
        }
        if let Some(email) = author
            .email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let _ = write!(entry, ". Email: \\email{{{email}}}");
        }
        corres_entries.push(entry);
    }

    if !corres_entries.is_empty() {
        lines.push(format!("\\corres{{{}}}", corres_entries.join("; ")));
    }

    lines.join("\n")
}

/// Escape plain-text LaTeX special characters (`_`, `%`, `&`, `#`) and wrap
/// bare `http(s)://...` URLs in `\url{...}` for `[paper]` backmatter fields
/// (`funding`, `data-availability`, `conflicts-of-interest`, etc.), while
/// preserving intentional LaTeX commands such as `\url{...}`, `\href{...}{...}`,
/// and already-escaped sequences (`\_`, `\%`, `\&`, `\#`).
fn escape_backmatter(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < bytes.len() {
        let rest = &input[i..];

        // Preserve `\url{...}` verbatim and the URL argument of `\href{...}{...}`
        // verbatim (leaving the second `\href` argument to normal escaping).
        if let Some(prefix) = [r"\url{", r"\href{"]
            .into_iter()
            .find(|p| rest.starts_with(p))
            && let Some(end) = find_matching_brace(input, i + prefix.len() - 1)
        {
            out.push_str(&input[i..=end]);
            i = end + 1;
            continue;
        }

        // Preserve intentional LaTeX commands (`\emph`, `\textbf`, etc.) and
        // already-escaped symbols (`\_`, `\%`, `\&`, `\#`, `\\`, ...).
        if bytes[i] == b'\\' {
            out.push('\\');
            i += 1;
            if i < bytes.len() {
                if bytes[i].is_ascii_alphabetic() {
                    let start = i;
                    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    out.push_str(&input[start..i]);
                } else if let Some(ch) = input[i..].chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                }
            }
            continue;
        }

        // Wrap bare `http://...` and `https://...` URLs in `\url{...}`.
        if rest.starts_with("http://") || rest.starts_with("https://") {
            let mut end = i;
            while end < bytes.len() {
                let b = bytes[end];
                if b.is_ascii_whitespace() || matches!(b, b'<' | b'>' | b'"' | b'\'' | b'{' | b'}')
                {
                    break;
                }
                end += 1;
            }
            let url = trim_url_trailing_punctuation(&input[i..end]);
            out.push_str(r"\url{");
            for ch in url.chars() {
                // Inside a macro argument (e.g. `\dataavailability{...}`), `%`
                // and `#` are tokenized before `\url` sees them; escaping them
                // keeps TeX happy while `url.sty`/`hyperref` renders them as-is.
                match ch {
                    '%' => out.push_str(r"\%"),
                    '#' => out.push_str(r"\#"),
                    _ => out.push(ch),
                }
            }
            out.push('}');
            i += url.len();
            continue;
        }

        let Some(ch) = rest.chars().next() else {
            break;
        };
        match ch {
            '_' => out.push_str(r"\_"),
            '%' => out.push_str(r"\%"),
            '&' => out.push_str(r"\&"),
            '#' => out.push_str(r"\#"),
            _ => out.push(ch),
        }
        i += ch.len_utf8();
    }

    out
}

/// Find the byte index of the `}` matching the `{` at `open_brace`.
fn find_matching_brace(s: &str, open_brace: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_brace;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Strip trailing sentence punctuation (and unmatched closing brackets) from a
/// bare URL so `https://example.com/a_b.` becomes `\url{https://example.com/a_b}.`.
fn trim_url_trailing_punctuation(mut url: &str) -> &str {
    while let Some(last) = url.chars().last() {
        let strip = match last {
            '.' | ',' | ';' | ':' | '!' | '?' => true,
            ')' => url.matches(')').count() > url.matches('(').count(),
            ']' => url.matches(']').count() > url.matches('[').count(),
            _ => false,
        };
        if strip {
            url = &url[..url.len() - last.len_utf8()];
        } else {
            break;
        }
    }
    url
}

/// Format optional `sn-jnl.cls` class options with a trailing comma when
/// non-empty, appending `lineno` on `--draft` without duplication.
fn format_springer_class_options(extra: &[String], draft: bool) -> String {
    let mut opts: Vec<&str> = Vec::new();
    for item in extra {
        let trimmed = item.trim();
        if !trimmed.is_empty() && !opts.contains(&trimmed) {
            opts.push(trimmed);
        }
    }
    if draft && !opts.contains(&"lineno") {
        opts.push("lineno");
    }
    if opts.is_empty() {
        String::new()
    } else {
        format!("{},", opts.join(","))
    }
}

/// Prevent duplicate `lineno` loading or activation for classes that load it
/// themselves (MDPI loads `[right]{lineno}` and enables `\linenumbers` in
/// `submit` mode; Springer Nature `sn-jnl.cls` enables `vruler` via `[lineno]`).
fn adjust_linenumbers(
    journal: &str,
    config: &Config,
    values: &mut BTreeMap<String, String>,
    options: &BuildOptions,
) {
    if journal == "mdpi" {
        let is_submit = values.get("mdpi-status").map(String::as_str) == Some("submit");
        let fragment = if !is_submit && options.draft {
            "\\AtBeginDocument{\\linenumbers}\n".to_string()
        } else {
            String::new()
        };
        values.insert("linenumbers".to_string(), fragment);
    } else if journal == "springer" {
        values.insert(
            "springer-class-options".to_string(),
            format_springer_class_options(&config.paper.springer_options, options.draft),
        );
        values.insert("linenumbers".to_string(), String::new());
    } else if journal == "springer-final" {
        let fragment = if options.draft {
            "\\usepackage[switch]{lineno}\n\\linenumbers\n".to_string()
        } else {
            String::new()
        };
        values.insert("linenumbers".to_string(), fragment);
    }
}

/// Inline `listings-rust.tex` and `commands.tex` from `build_dir` so single-file
/// publisher submissions (Springer Nature) contain zero `\input{...}` commands.
fn insert_inlined_preamble_assets(
    build_dir: &Path,
    values: &mut BTreeMap<String, String>,
) -> Result<()> {
    let listings_path = build_dir.join("listings-rust.tex");
    let listings = if listings_path.is_file() {
        std::fs::read_to_string(&listings_path)
            .with_context(|| format!("cannot read {}", listings_path.display()))?
    } else {
        crate::assets::listings_rust()
    };
    values.insert("listings-rust".to_string(), listings);

    let commands_path = build_dir.join("commands.tex");
    let commands = if commands_path.is_file() {
        std::fs::read_to_string(&commands_path)
            .with_context(|| format!("cannot read {}", commands_path.display()))?
    } else {
        crate::assets::COMMANDS_TEX.to_string()
    };
    values.insert("commands".to_string(), commands);
    Ok(())
}

/// Append a section's LaTeX to `paper`, either inlined (single-file submission)
/// or via `\input{...}`.
fn append_section(paper: &mut String, tex_path: &Path, tex_name: &str, inline: bool) -> Result<()> {
    if inline {
        let body = std::fs::read_to_string(tex_path)
            .with_context(|| format!("cannot read {}", tex_path.display()))?;
        paper.push_str(&body);
    } else {
        paper.push_str(&format!(r"\input{{{tex_name}}}"));
    }
    Ok(())
}

/// Enforce that a single-file publisher submission (such as Springer Nature)
/// contains no unresolved `\input{...}` commands in the assembled `.tex` file.
fn ensure_single_file_submission(
    paper: &str,
    single_file_submission: bool,
    journal: &str,
) -> Result<()> {
    if single_file_submission && paper.contains(r"\input{") {
        bail!(
            "single-file submission for journal {journal:?} must not contain \\input{{...}} in assembled paper.tex"
        );
    }
    Ok(())
}

/// Label a section's own labels as appendices, so that cleveref prints
/// "Appendix A" rather than "Section A".
fn as_appendix(tex: &Path) -> Result<()> {
    let text =
        std::fs::read_to_string(tex).with_context(|| format!("cannot read {}", tex.display()))?;
    std::fs::write(tex, text.replace(r"\label{sec:", r"\label[appendix]{sec:"))
        .with_context(|| format!("cannot write {}", tex.display()))
}

/// Assemble a preview of one section: the journal's template, that section, and
/// the bibliography.
///
/// Cross-references to *other* sections print as `??`; the section's own labels
/// resolve.
pub fn preview(
    root: &Path,
    config: &Config,
    build_dir: &Path,
    options: &BuildOptions,
    section: &Section,
    appendix: bool,
    document: &str,
) -> Result<Assembled> {
    let (name, profile) = config.journal(options.journal.as_deref())?;

    builder::copy_assets(root, config, build_dir, options.local_bib)?;
    copy_journal_assets(build_dir, &profile)?;

    let mut values = metadata(root, config, &name, &profile)?;
    values.extend(builder::fragments(options));
    adjust_linenumbers(&name, config, &mut values, options);
    if profile.single_file_submission {
        insert_inlined_preamble_assets(build_dir, &mut values)?;
    }
    let mut paper = template::render(profile.template, &values)?;
    let figures_name = if profile.single_file_submission {
        ""
    } else {
        layout::FIGURES
    };

    let tex = builder::build_section(
        root,
        config,
        options,
        build_dir,
        &section.markdown,
        &section.tex_name,
        root,
        figures_name,
    )?;

    if appendix && !profile.before_appendices.is_empty() {
        paper.push('\n');
        paper.push_str(&template::render(profile.before_appendices, &values)?);
    }

    paper.push('\n');
    if appendix {
        as_appendix(&tex)?;
        paper.push_str(&format!(r"\begin{{{}}}", profile.appendix_environment));
        paper.push('\n');
    }
    append_section(
        &mut paper,
        &tex,
        &section.tex_name,
        profile.single_file_submission,
    )?;
    if appendix {
        paper.push('\n');
        paper.push_str(&format!(r"\end{{{}}}", profile.appendix_environment));
    } else if !profile.before_appendices.is_empty() {
        paper.push('\n');
        paper.push_str(&template::render(profile.before_appendices, &values)?);
    }

    let biblatex =
        Citations::from_preamble(&builder::preamble(config, root, options)) == Citations::Biblatex;
    if !profile.before_bibliography.is_empty() {
        paper.push('\n');
        paper.push_str(&template::render(profile.before_bibliography, &values)?);
    }
    if !biblatex {
        paper.push('\n');
        paper.push_str(r"\bibliography{references}");
    }
    if !profile.after_bibliography.is_empty() {
        paper.push('\n');
        paper.push_str(&template::render(profile.after_bibliography, &values)?);
    }
    paper.push('\n');
    paper.push_str(r"\end{document}");

    ensure_single_file_submission(&paper, profile.single_file_submission, &name)?;

    let path = build_dir.join(document);
    std::fs::write(&path, paper).with_context(|| format!("cannot write {}", path.display()))?;

    Ok(Assembled {
        tex: path,
        bibtex: !biblatex,
        output: None,
    })
}

fn copy_journal_assets(build_dir: &Path, profile: &Profile) -> Result<()> {
    for (name, contents) in profile.files {
        let path = build_dir.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }

        std::fs::write(&path, contents)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publishers;

    const ONE_AUTHOR: &str = r#"
[[authors]]
name = "Ada M. Lovelace"
orcid = "0000-0001-2345-6789"
email = "a.lovelace@example.org"
affiliations = [1]
corresponding = true

[[affiliations]]
id = 1
department = "Department of Computing"
organization = "Example University"
city = "London"
state = "LDN"
postcode = "WC1E"
country = "United Kingdom"
"#;

    fn paper_config(journal: &str, title: &str, extra: &str) -> Config {
        toml::from_str(&format!(
            "[project]\ntitle = [{title:?}]\n{extra}\n{ONE_AUTHOR}\n[paper]\njournal = {journal:?}\n"
        ))
        .unwrap()
    }

    #[test]
    fn the_configuration_becomes_the_template_variables() {
        let dir = tempfile::tempdir().unwrap();
        let config = paper_config(
            "elsevier",
            "A Study of Things",
            "short-title = \"A Study\"\nabstract = \"  The abstract.  \"\n\
             keywords = [\"tensors\", \"matrices\"]\n",
        );
        let profile = publishers::profile("elsevier").unwrap();
        let values = metadata(dir.path(), &config, "elsevier", &profile).unwrap();

        assert_eq!(values["title"], "A Study of Things");
        assert_eq!(values["title-caps"], "A STUDY OF THINGS");
        assert_eq!(values["short-title"], "A Study");
        assert_eq!(values["abstract"], "The abstract.");
        assert_eq!(values["keywords"], "tensors, matrices");
        assert_eq!(values["keywords-semicolon"], "tensors; matrices");
        assert_eq!(values["short-authors"], "Lovelace A. M.");
        assert_eq!(values["mdpi-journal"], "applsci");
        assert_eq!(values["mdpi-status"], "submit");
        assert_eq!(values["mdpi-author-mode"], "oneauthor");
        assert_eq!(values["macros"], "");
        assert_eq!(
            values["funding"],
            "This research received no external funding."
        );
        assert_eq!(
            values["data-availability"],
            "Data are contained within the article."
        );
        assert_eq!(
            values["conflicts-of-interest"],
            "The author declares no conflicts of interest."
        );
    }

    #[test]
    fn single_author_formatting_matches_all_four_journals() {
        let dir = tempfile::tempdir().unwrap();

        let els_cfg = paper_config("elsevier", "T", "");
        let els_prof = publishers::profile("elsevier").unwrap();
        let els = metadata(dir.path(), &els_cfg, "elsevier", &els_prof).unwrap();
        assert!(
            els["authors-block"]
                .contains(r"\author[1]{Ada M. Lovelace}[orcid=0000-0001-2345-6789]")
        );
        assert!(els["authors-block"].contains(r"\cormark[1]"));
        assert!(
            !els["authors-block"].contains("postcode"),
            "{}",
            els["authors-block"]
        );

        let mdpi_cfg = paper_config("mdpi", "T", "");
        let mdpi_prof = publishers::profile("mdpi").unwrap();
        let mdpi = metadata(dir.path(), &mdpi_cfg, "mdpi", &mdpi_prof).unwrap();
        assert_eq!(mdpi["mdpi-author-mode"], "oneauthor");
        assert!(mdpi["authors-block"].contains(r"\Author{Ada M. Lovelace $^{1}$\orcidA{}}"));
        assert!(mdpi["authors-block"].contains("LDN WC1E, United Kingdom; a.lovelace@example.org"));

        let sn_cfg = paper_config("springer", "T", "");
        let sn_prof = publishers::profile("springer").unwrap();
        let sn = metadata(dir.path(), &sn_cfg, "springer", &sn_prof).unwrap();
        assert!(
            sn["authors-block"].contains(
                r"\author*[1]{\fnm{Ada M.} \sur{Lovelace}}\email{a.lovelace@example.org}"
            )
        );
        assert!(sn["authors-block"].contains(r"\affil*[1]{\orgdiv{Department of Computing}, \orgname{Example University}, \orgaddress{\city{London}, \postcode{WC1E}, \state{LDN}, \country{United Kingdom}}}"));

        let wiley_cfg = paper_config("wiley", "T", "");
        let wiley_prof = publishers::profile("wiley").unwrap();
        let wiley = metadata(dir.path(), &wiley_cfg, "wiley", &wiley_prof).unwrap();
        assert_eq!(wiley["wiley-citation-authors"], r"\author{Lovelace A. M.}");
        assert!(wiley["authors-block"].contains(r"\authormark{LOVELACE A. M.}"));
        assert!(wiley["authors-block"].contains(r"\titlemark{T}"));
        assert!(wiley["authors-block"].contains(r"\address[1]{\orgdiv{Department of Computing}, \orgname{Example University}, \orgaddress{\state{LDN}, \country{United Kingdom}}}"));
        assert!(wiley["authors-block"].contains(r"\corres{Ada M. Lovelace, Department of Computing, Example University, London, LDN, United Kingdom. Email: \email{a.lovelace@example.org}}"));
    }

    #[test]
    fn multi_author_formatting_handles_coauthors_and_modes() {
        let dir = tempfile::tempdir().unwrap();
        let raw = r#"
[project]
title = ["Multi Author Study"]

[[authors]]
name = "Ada Lovelace"
orcid = "0000-0001-0000-0001"
email = "ada@example.org"
affiliations = [1]
corresponding = true

[[authors]]
name = "Grace Hopper"
email = "grace@example.org"
affiliations = [1, 2]

[[affiliations]]
id = 1
organization = "University One"
city = "London"
country = "UK"

[[affiliations]]
id = 2
organization = "University Two"
city = "New Haven"
state = "CT"
country = "USA"

[paper]
journal = "mdpi"
"#;
        let config: Config = toml::from_str(raw).unwrap();
        let mdpi_prof = publishers::profile("mdpi").unwrap();
        let mdpi = metadata(dir.path(), &config, "mdpi", &mdpi_prof).unwrap();
        assert_eq!(mdpi["mdpi-author-mode"], "moreauthors");
        assert_eq!(mdpi["short-authors"], "Lovelace A., Hopper G.");
        assert!(
            mdpi["authors-block"]
                .contains(r"\Author{Ada Lovelace $^{1,*}$\orcidA{} and Grace Hopper $^{1,2}$}")
        );
        assert!(mdpi["authors-block"].contains(r"\AuthorCitation{Lovelace, A.; Hopper, G.}"));
        assert!(
            mdpi["authors-block"]
                .contains(r"\corres{Correspondence: ada@example.org (Lovelace A.)}")
        );

        let sn_prof = publishers::profile("springer").unwrap();
        let sn = metadata(dir.path(), &config, "springer", &sn_prof).unwrap();
        assert!(
            sn["authors-block"]
                .contains(r"\author*[1]{\fnm{Ada} \sur{Lovelace}}\email{ada@example.org}")
        );
        assert!(
            sn["authors-block"]
                .contains(r"\author[1,2]{\fnm{Grace} \sur{Hopper}}\email{grace@example.org}")
        );
        assert!(sn["authors-block"].contains(r"\affil*[1]"));
        assert!(sn["authors-block"].contains(r"\affil[2]"));
    }

    #[test]
    fn optional_macros_tex_is_input_or_inlined_for_single_file_submissions() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("macros.tex"), "\\newcommand{\\foo}{bar}\n").unwrap();

        let els_cfg = paper_config("elsevier", "T", "");
        let els_prof = publishers::profile("elsevier").unwrap();
        let els = metadata(dir.path(), &els_cfg, "elsevier", &els_prof).unwrap();
        assert_eq!(els["macros"], "\n\\input{macros.tex}");

        let sn_cfg = paper_config("springer", "T", "");
        let sn_prof = publishers::profile("springer").unwrap();
        let sn = metadata(dir.path(), &sn_cfg, "springer", &sn_prof).unwrap();
        assert_eq!(sn["macros"], "\n\\newcommand{\\foo}{bar}");
    }

    #[test]
    fn mdpi_options_and_linenumbers_are_handled_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let config: Config = toml::from_str(&format!(
            r#"
[project]
title = ["Mesh Generation"]
keywords = ["mesh generation", "quadrilateral meshing"]
{ONE_AUTHOR}
[paper]
journal = "mdpi"
mdpi-journal = "mathematics"
mdpi-status = "accept"
funding = "Grant 123."
data-availability = "Open at Zenodo."
conflicts-of-interest = "None."
"#
        ))
        .unwrap();

        let profile = publishers::profile("mdpi").unwrap();
        let mut values = metadata(dir.path(), &config, "mdpi", &profile).unwrap();
        assert_eq!(
            values["keywords-semicolon"],
            "mesh generation; quadrilateral meshing"
        );
        assert_eq!(values["mdpi-journal"], "mathematics");
        assert_eq!(values["mdpi-status"], "accept");
        assert_eq!(values["funding"], "Grant 123.");
        assert_eq!(values["data-availability"], "Open at Zenodo.");
        assert_eq!(values["conflicts-of-interest"], "None.");

        let draft_opts = BuildOptions {
            draft: true,
            ..Default::default()
        };
        values.extend(builder::fragments(&draft_opts));
        adjust_linenumbers("mdpi", &config, &mut values, &draft_opts);
        assert_eq!(values["linenumbers"], "\\AtBeginDocument{\\linenumbers}\n");

        // In submit mode, mdpi.cls already enables lineno; no duplicate injection.
        values.insert("mdpi-status".to_string(), "submit".to_string());
        adjust_linenumbers("mdpi", &config, &mut values, &draft_opts);
        assert_eq!(values["linenumbers"], "");
    }

    #[test]
    fn springer_options_and_draft_lineno_are_handled_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let config: Config = toml::from_str(&format!(
            r#"
[project]
title = ["Comparative Evaluation"]
keywords = ["mesh generation", "quadrilateral meshing", "finite element analysis", "Delaunay triangulation"]
{ONE_AUTHOR}
[paper]
journal = "springer"
springer-style = "sn-basic"
springer-options = ["referee", "iicol"]
funding = "No external funding."
code-availability = "Available at https://github.com/example/mesher."
author-contributions = "Single author."
"#
        ))
        .unwrap();

        let profile = publishers::profile("springer").unwrap();
        let mut values = metadata(dir.path(), &config, "springer", &profile).unwrap();
        assert_eq!(values["springer-style"], "sn-basic");
        assert_eq!(values["springer-class-options"], "referee,iicol,");
        assert_eq!(values["ethics-approval"], "Not applicable.");
        assert_eq!(
            values["code-availability"],
            r"Available at \url{https://github.com/example/mesher}."
        );
        assert_eq!(values["author-contributions"], "Single author.");

        let draft_opts = BuildOptions {
            draft: true,
            ..Default::default()
        };
        values.extend(builder::fragments(&draft_opts));
        adjust_linenumbers("springer", &config, &mut values, &draft_opts);
        assert_eq!(values["springer-class-options"], "referee,iicol,lineno,");
        assert_eq!(values["linenumbers"], "");

        // Duplicate `lineno` in springer-options is not emitted twice on --draft.
        let config_lineno: Config = toml::from_str(&format!(
            "[project]\ntitle = [\"T\"]\n{ONE_AUTHOR}\n[paper]\njournal = \"springer\"\nspringer-options = \"referee, lineno\"\n"
        ))
        .unwrap();
        let mut values2 = metadata(dir.path(), &config_lineno, "springer", &profile).unwrap();
        adjust_linenumbers("springer", &config_lineno, &mut values2, &draft_opts);
        assert_eq!(values2["springer-class-options"], "referee,lineno,");
        assert_eq!(values2["linenumbers"], "");
    }

    #[test]
    fn an_unknown_mdpi_status_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let config: Config = toml::from_str(&format!(
            "[project]\ntitle = [\"T\"]\n{ONE_AUTHOR}\n[paper]\njournal = \"mdpi\"\nmdpi-status = \"draft\"\n"
        ))
        .unwrap();
        let profile = publishers::profile("mdpi").unwrap();
        let error = metadata(dir.path(), &config, "mdpi", &profile).unwrap_err();
        assert!(format!("{error}").contains("mdpi-status"), "{error}");
    }

    #[test]
    fn the_keys_a_paper_does_not_have_leave_their_variables_empty() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = paper_config("elsevier", "A Study of Things", "");
        let profile = publishers::profile("elsevier").unwrap();
        let values = metadata(dir.path(), &cfg, "elsevier", &profile).unwrap();

        assert_eq!(values["short-title"], "");
        assert_eq!(values["abstract"], "");
        assert_eq!(values["keywords"], "");
    }

    #[test]
    fn backmatter_escapes_specials_and_wraps_bare_urls() {
        assert_eq!(
            escape_backmatter("Source code is available at https://github.com/example/mesher."),
            r"Source code is available at \url{https://github.com/example/mesher}."
        );
        assert_eq!(
            escape_backmatter("Grant #123 & 50% funded via project_alpha."),
            r"Grant \#123 \& 50\% funded via project\_alpha."
        );
        assert_eq!(
            escape_backmatter(r"Grant \#123 \& 50\% via project\_alpha."),
            r"Grant \#123 \& 50\% via project\_alpha."
        );
        assert_eq!(
            escape_backmatter(
                r"See \url{https://github.com/example/mesher} and \href{https://example.com/a_b}{repo_name}."
            ),
            r"See \url{https://github.com/example/mesher} and \href{https://example.com/a_b}{repo\_name}."
        );
        assert_eq!(
            escape_backmatter("(https://en.wikipedia.org/wiki/Mesh_(geometry))."),
            r"(\url{https://en.wikipedia.org/wiki/Mesh_(geometry)})."
        );
        assert_eq!(
            escape_backmatter("https://example.com/a%20b#sec_1."),
            r"\url{https://example.com/a\%20b\#sec_1}."
        );
    }

    #[test]
    fn a_paper_without_a_title_or_author_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let profile = publishers::profile("elsevier").unwrap();

        let no_title: Config = toml::from_str(&format!("[project]\n{ONE_AUTHOR}")).unwrap();
        let error = metadata(dir.path(), &no_title, "elsevier", &profile).unwrap_err();
        assert!(format!("{error}").contains("title"), "{error}");

        let no_author: Config = toml::from_str("[project]\ntitle = [\"T\"]\n").unwrap();
        let error = metadata(dir.path(), &no_author, "elsevier", &profile).unwrap_err();
        assert!(format!("{error}").contains("author"), "{error}");
    }

    #[test]
    fn year_defaults_to_next_year_and_can_be_overridden_in_paper_or_project() {
        let dir = tempfile::tempdir().unwrap();
        let wiley = publishers::profile("wiley").unwrap();

        let default_cfg = paper_config("wiley", "Continuation Paper", "");
        let default_vals = metadata(dir.path(), &default_cfg, "wiley", &wiley).unwrap();
        assert_eq!(
            default_vals["year"],
            crate::config::default_year().to_string()
        );

        let paper_override: Config = toml::from_str(&format!(
            "[project]\ntitle = [\"T\"]\n{ONE_AUTHOR}\n[paper]\njournal = \"wiley\"\nyear = 2028\n"
        ))
        .unwrap();
        let vals = metadata(dir.path(), &paper_override, "wiley", &wiley).unwrap();
        assert_eq!(vals["year"], "2028");

        let project_override: Config = toml::from_str(&format!(
            "[project]\ntitle = [\"T\"]\nyear = 2029\n{ONE_AUTHOR}\n[paper]\njournal = \"wiley\"\n"
        ))
        .unwrap();
        let vals_proj = metadata(dir.path(), &project_override, "wiley", &wiley).unwrap();
        assert_eq!(vals_proj["year"], "2029");

        let bad_year: Config = toml::from_str(&format!(
            "[project]\ntitle = [\"T\"]\n{ONE_AUTHOR}\n[paper]\njournal = \"wiley\"\nyear = 27\n"
        ))
        .unwrap();
        assert!(metadata(dir.path(), &bad_year, "wiley", &wiley).is_err());
    }
}
