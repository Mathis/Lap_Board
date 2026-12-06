#!/usr/bin/perl
# Wraps the texts shown in the user interface with tr(...) so they can be translated.
# Usage: perl wrap_tr.pl < file.rs > out.rs
use strict; use warnings;
local $/; my $src = <STDIN>;
my $STR = '"(?:[^"\x5c]|\x5c.)*+"';
my $D = '(?(DEFINE)(?<bal>\((?:[^()"]++|' . $STR . '|(?&bal))*\))(?<arg>(?:[^(),"]++|' . $STR . '|(?&bal))+))';
my $LIT = '(?:' . $STR . '|&?format!(?&bal))';
my $n = 0;
sub sub_all { my ($pat, $code) = @_; my $re = qr/$pat$D/; my $c = 0; $src =~ s/$re/$c++; $code->()/ge; $n += $c; }
# 1. RichText::new(anything)
sub_all('RichText::new\(\s*((?!tr\()(?&arg))\s*\)', sub { "RichText::new(tr($1))" });
# 2. any argument
for my $m (qw(on_hover_text on_disabled_hover_text hint_text suffix)) {
  sub_all('\.' . $m . '\(\s*((?!tr\()(?&arg))\s*\)', sub { ".$m(tr($1))" });
}
# 3. literal / format! only
for my $m ('\.label', '\.button', '\.small_button', 'Label::new', 'Button::new', '\.selected_text') {
  sub_all('(' . $m . ')\(\s*(' . $LIT . ')\s*\)', sub { "$1(tr($2))" });
}
sub_all('(\.checkbox\(\s*(?&arg),\s*)(' . $LIT . ')(\s*\))', sub { "$1tr($2)$3" });
sub_all('(\.selectable_label\(\s*(?&arg),\s*)(' . $LIT . ')(\s*\))', sub { "$1tr($2)$3" });
sub_all('(\.selectable_value\(\s*(?&arg),\s*(?&arg),\s*)(' . $LIT . ')(\s*\))', sub { "$1tr($2)$3" });
# 4. painter text and text_fit: third argument, anything
sub_all('(\.text\(\s*(?&arg),\s*(?&arg),\s*)((?!tr\()(?&arg))(,)', sub { "$1tr($2)$3" });
sub_all('(\btext_fit\(\s*(?&arg),\s*(?&arg),\s*)((?!tr\()(?&arg))(,)', sub { "$1tr($2)$3" });
sub_all('(\.layout_no_wrap\(\s*)((?!tr\()(?&arg))(,)', sub { "$1tr($2)$3" });
sub_all('(LayoutJob::simple_singleline\(\s*)((?!tr\()(?&arg))(,)', sub { "$1tr($2)$3" });
print STDERR "$n\n";
print $src;
