% two figures in one file, named by specials
beginfig(1);
  special "glyph:period";
  special "unicode:002E";
  charwd := 250;
  fill fullcircle scaled 100 shifted (125,50);
endfig;
beginfig(2);
  special "glyph:uni0D15";
  charwd := 700;
  fill unitsquare scaled 600 shifted (50,0);
endfig;
end
