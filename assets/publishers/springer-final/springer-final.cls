%% springer-final.cls
%% Two-column final-production journal layout matching Springer Computational Mechanics
%% (210 x 279 mm trim, 18 mm side margins, 84 mm + 6 mm + 84 mm columns, 10/12.5 Times + sans headings).
\NeedsTeXFormat{LaTeX2e}
\ProvidesClass{springer-final}[2026/12/11 v1.0 Springer two-column final production layout]

\DeclareOption*{\PassOptionsToClass{\CurrentOption}{article}}
\ProcessOptions\relax
\LoadClass[twoside,twocolumn,fleqn,10pt]{article}

\RequirePackage{iftex}
\ifPDFTeX
  \pdfminorversion=7
  \pdfsuppresswarningpagegroup=1
  \RequirePackage[T1]{fontenc}
  \RequirePackage[utf8]{inputenc}
\fi
\RequirePackage[
  paperwidth=210mm,
  paperheight=279mm,
  left=18mm,
  right=18mm,
  top=20.85mm,
  textheight=243.86mm,
  headheight=12pt,
  headsep=4.8mm,
  footskip=10.5mm,
  columnsep=6mm
]{geometry}

\PassOptionsToPackage{fleqn}{amsmath}
\RequirePackage{amsmath}
\providecommand\hmmax{0}
\providecommand\bmmax{0}
\ifPDFTeX
  \IfFileExists{binhex.tex}{%
    \RequirePackage{newtxtext}%
    \RequirePackage{newtxmath}%
    \RequirePackage{newtxtt}%
  }{%
    \RequirePackage{txfonts}%
  }%
  \RequirePackage[scaled=0.94]{PTSans}
  \IfFileExists{microtype.sty}{\RequirePackage{microtype}}{}
\fi
\RequirePackage{bm}
\RequirePackage{mathrsfs}
\DeclareFontFamily{U}{rsfs}{\skewchar\font127 }
\DeclareFontShape{U}{rsfs}{m}{n}{<-6> rsfs5 <6-8> rsfs7 <8-> rsfs10}{}
\RequirePackage[numbers,sort&compress]{natbib}
\RequirePackage{graphicx}
\RequirePackage{multirow}
\RequirePackage{xcolor}
\RequirePackage{textcomp}
\RequirePackage{booktabs}
\providecommand{\botrule}{\bottomrule}
\RequirePackage{stfloats}

\def\springer@journalname{Computational Mechanics}
\def\springer@pubyear{2027}
\newcommand{\springerjournal}[1]{\gdef\springer@journalname{#1}}
\newcommand{\springeryear}[1]{\gdef\springer@pubyear{#1}}

% Exact 10/12.5 body leading, 8.5/10.5 caption/table/reference size, and 8/9.5 footnote size.
\renewcommand\normalsize{%
   \@setfontsize\normalsize{10}{12.5}%
   \abovedisplayskip 7.5\p@ \@plus2\p@ \@minus1.5\p@
   \abovedisplayshortskip 2\p@ \@plus2\p@
   \belowdisplayshortskip 5\p@ \@plus2\p@ \@minus1.5\p@
   \belowdisplayskip \abovedisplayskip
   \let\@listi\@listI}
\normalsize

\renewcommand\small{%
   \@setfontsize\small{8.5}{10.5}%
   \abovedisplayskip 5\p@ \@plus2\p@ \@minus2\p@
   \abovedisplayshortskip \z@ \@plus2\p@
   \belowdisplayshortskip 3\p@ \@plus2\p@ \@minus1.5\p@
   \def\@listi{\leftmargin\leftmargini
               \topsep 3\p@ \@plus1.5\p@ \@minus1.5\p@
               \parsep 1.5\p@ \@plus\p@ \@minus\p@
               \itemsep \parsep}%
   \belowdisplayskip \abovedisplayskip}

\renewcommand\footnotesize{%
   \@setfontsize\footnotesize{8}{9.5}%
   \abovedisplayskip 4\p@ \@plus2\p@ \@minus2\p@
   \belowdisplayskip \abovedisplayskip}

\renewcommand\scriptsize{\@setfontsize\scriptsize{7}{8.5}}
\renewcommand\tiny{\@setfontsize\tiny{5.5}{6.5}}
\renewcommand\large{\@setfontsize\large{12}{14.5}}
\renewcommand\Large{\@setfontsize\Large{14.5}{17.5}}
\renewcommand\LARGE{\@setfontsize\LARGE{17}{20.5}}

\setlength{\mathindent}{0pt}
\setlength{\parindent}{1em}
\setlength{\parskip}{0pt}

% Two-column float placement parameters tuned to prevent end-of-article float drift.
\renewcommand{\topfraction}{0.90}
\renewcommand{\bottomfraction}{0.85}
\renewcommand{\dbltopfraction}{0.90}
\renewcommand{\textfraction}{0.08}
\renewcommand{\floatpagefraction}{0.82}
\renewcommand{\dblfloatpagefraction}{0.82}
\setcounter{topnumber}{3}
\setcounter{bottomnumber}{2}
\setcounter{totalnumber}{4}
\setcounter{dbltopnumber}{2}
\setlength{\textfloatsep}{11pt plus 3pt minus 2pt}
\setlength{\dbltextfloatsep}{12pt plus 3pt minus 2pt}
\setlength{\floatsep}{9pt plus 2pt minus 2pt}
\setlength{\dblfloatsep}{10pt plus 2pt minus 2pt}

% Full-column hairline rule above first-page affiliation footnote block.
\renewcommand\footnoterule{%
  \kern-3\p@
  \hrule \@width \columnwidth \@height 0.4\p@
  \kern 4.6\p@}
\setlength{\footnotesep}{6.5\p@}
\setlength{\skip\footins}{12\p@ \@plus 4\p@ \@minus 2\p@}
\renewcommand\@makefntext[1]{%
  \parindent 1em%
  \noindent
  \ifx\@thefnmark\@empty
    #1%
  \else
    \hb@xt@1.4em{\hss\@makefnmark}#1%
  \fi}

% Running headers and footers matching Springer Computational Mechanics production pages.
\def\ps@springerfirst{%
  \let\@mkboth\@gobbletwo
  \let\@oddhead\@empty
  \let\@evenhead\@empty
  \def\@oddfoot{\normalfont\fontsize{8.5}{10}\selectfont Published online: \springer@pubyear\hfill\textbf{Springer}}%
  \let\@evenfoot\@oddfoot
}
\def\ps@springerfinal{%
  \let\@mkboth\@gobbletwo
  \def\@evenhead{%
    \vbox to \headheight{\vss
      \hbox to \textwidth{\hfill{\sffamily\fontsize{8}{10}\selectfont \springer@journalname}}%
      \vskip 2.4pt
      \hrule height 0.4pt width \textwidth
    }%
  }%
  \def\@oddhead{%
    \vbox to \headheight{\vss
      \hbox to \textwidth{{\sffamily\fontsize{8}{10}\selectfont \springer@journalname}\hfill}%
      \vskip 2.4pt
      \hrule height 0.4pt width \textwidth
    }%
  }%
  \def\@evenfoot{\normalfont\fontsize{9}{11}\selectfont\textbf{Springer}\hfill}%
  \def\@oddfoot{\hfill\normalfont\fontsize{9}{11}\selectfont\textbf{Springer}}%
}
\pagestyle{springerfinal}

% Sectioning: flush-left bold humanist sans-serif with hanging numbers and zero indent after headings.
\def\@seccntformat#1{\csname the#1\endcsname\hspace{0.55em}}
\renewcommand\section{\@startsection{section}{1}{\z@}%
  {-13pt \@plus -3pt \@minus -2pt}%
  {5.5pt \@plus 1.5pt}%
  {\sffamily\bfseries\fontsize{12}{14.5}\selectfont\raggedright}}
\renewcommand\subsection{\@startsection{subsection}{2}{\z@}%
  {-10.5pt \@plus -2.5pt \@minus -1.5pt}%
  {4pt \@plus 1pt}%
  {\sffamily\bfseries\fontsize{10}{12.5}\selectfont\raggedright}}
\renewcommand\subsubsection{\@startsection{subsubsection}{3}{\z@}%
  {-9pt \@plus -2pt \@minus -1pt}%
  {3.5pt \@plus 1pt}%
  {\sffamily\bfseries\fontsize{9.5}{12}\selectfont\raggedright}}
\renewcommand\paragraph{\@startsection{paragraph}{4}{\z@}%
  {6pt \@plus 1.5pt \@minus 1pt}%
  {-0.6em}%
  {\normalfont\normalsize\bfseries\itshape}}
\renewcommand\subparagraph{\@startsection{subparagraph}{5}{\parindent}%
  {4pt \@plus 1pt}%
  {-0.6em}%
  {\normalfont\normalsize\itshape}}

% Captions: bold sans-serif "Fig. N" / "Table N" without colon, 8.5/10.5 Times caption body.
\renewcommand{\figurename}{Fig.}
\renewcommand{\tablename}{Table}
\def\xpaper@captype@table{table}
\long\def\@makecaption#1#2{%
  \ifx\@captype\xpaper@captype@table
    \vskip\z@
    {\small\raggedright{\sffamily\bfseries #1}\hspace{0.6em}#2\par}%
    \vskip 5\p@
  \else
    \vskip 6\p@
    \sbox\@tempboxa{\small{\sffamily\bfseries #1}\hspace{0.6em}#2}%
    \ifdim \wd\@tempboxa >\hsize
      {\small{\sffamily\bfseries #1}\hspace{0.6em}#2\par}%
    \else
      \global \@minipagefalse
      \hb@xt@\hsize{\box\@tempboxa\hfil}%
    \fi
    \vskip\z@
  \fi
}

% Compact 8.5pt numbered bibliography flowing directly in the two-column body (via natbib).
\providecommand{\bibcommenthead}{}
\setlength{\bibsep}{2pt \@plus 0.5pt}
\renewcommand{\bibfont}{\small}
\renewcommand{\@biblabel}[1]{#1.}
\providecommand\@LN[2]{}
\providecommand\@LN@col[1]{}
\AtBeginDocument{\allowdisplaybreaks}

% Appendices environment: "Appendix A  Title" headings and (A1), A1 numbering.
\newif\if@xpaper@inappendix \@xpaper@inappendixfalse
\newenvironment{appendices}{%
  \par
  \@xpaper@inappendixtrue
  \setcounter{section}{0}%
  \setcounter{subsection}{0}%
  \gdef\thesection{\@Alph\c@section}%
  \def\@seccntformat##1{%
    \expandafter\ifx\csname ##1\endcsname\section
      Appendix~\thesection\hspace{0.65em}%
    \else
      \csname the##1\endcsname\hspace{0.55em}%
    \fi
  }%
  \@addtoreset{equation}{section}%
  \@addtoreset{figure}{section}%
  \@addtoreset{table}{section}%
  \renewcommand{\theequation}{\thesection\arabic{equation}}%
  \renewcommand{\thefigure}{\thesection\arabic{figure}}%
  \renewcommand{\thetable}{\thesection\arabic{table}}%
  \gdef\theHfigure{\@Alph\c@section.\arabic{figure}}%
  \gdef\theHtable{\@Alph\c@section.\arabic{table}}%
  \gdef\theHequation{\@Alph\c@section.\arabic{equation}}%
}{\par}
\endinput
