% -I test: mpfont run -I inc uses-include
input helper;
outputformat := "svg";
outputtemplate := "%j-%c.svg";
beginfig(3);
  fill helpershape;
endfig;
end
