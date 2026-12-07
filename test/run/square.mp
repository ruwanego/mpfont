% Thottingal 2025, Listing 1: parametric square. Run: mpfont run square
outputformat := "svg";
outputtemplate := "%j-%c.svg";
beginfig(1);
  side := 10;
  draw (0,0)--(side,0)--(side,side)--(0,side)--(0,0);
endfig;
end
