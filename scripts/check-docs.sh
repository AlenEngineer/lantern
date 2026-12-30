#!/usr/bin/env bash
# Fails on a phrase that names something a change retired, anywhere in the
# code or the docs, also where it wraps onto the next line. A change that
# retires a name adds its phrases to `retired` below (ARCHITECTURE.md, "Docs
# and comments"). CI runs it.
#
# Left out, since they tell the history: CHANGELOG.md, ARCHITECTURE.md's
# glossary and docs/ROADMAP.md's "Phone remote", which says it was written
# before #423.
#
#   scripts/check-docs.sh
set -euo pipefail
cd "$(dirname "$0")/.."

# Perl patterns, a space standing for any gap between two words. Live and Run
# were modes until #423 made them Show; a `Live` step, in backticks, is not one.
retired='(?i:in|or|and|with|as) Live\b|\bLive mode\b|\bRun (?:mode|starts)\b'

git grep --no-color -Ilz '' -- . ':!CHANGELOG.md' ':!scripts/check-docs.sh' |
    RETIRED=$retired perl -0ne '
        BEGIN {
            # A gap: spaces, or a line end and the next line'\''s comment or quote marks.
            $gap = qr{[ \t]+|[ \t]*\r?\n[ \t]*(?:(?://[/!]?|[#*>])[ \t]*)*};
            ($re = $ENV{RETIRED}) =~ s{ }{(?:$gap)}g;
            %history = ("ARCHITECTURE.md" => "Glossary", "docs/ROADMAP.md" => "Phone remote");
        }
        chomp(my $file = $_);
        open my $in, "<", $file or die "$file: $!\n";
        my $text = do { local $/; <$in> };
        if (my $section = $history{$file}) {
            # Blanked, not cut, so the line numbers hold.
            $text =~ s{^## \Q$section\E\r?\n.*?(?=^## |\z)}{$& =~ tr/\n//cdr}mse
                or die "$file has no section \"$section\" to leave out\n";
        }
        while ($text =~ /\b(?:$re)/g) {
            my $line = 1 + substr($text, 0, $-[0]) =~ tr/\n//;
            (my $hit = $&) =~ s/$gap/ /g;
            print STDERR "$file:$line: retired phrase: $hit\n";
            $bad = 1;
        }
        END {
            print STDERR "Say what it is called now. A name in the code goes in backticks (`Live`), and passes.\n" if $bad;
            $? ||= $bad ? 1 : 0;
        }
    ' || exit 1
echo "no retired phrase in the code or the docs"
