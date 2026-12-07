% curves + straight stem, anchor via label (Nupuram: def anchor = label enddef),
% advance width from setbounds (charwd = 0)
beginfig(0);
  fill (100,0)--(180,0)--(180,500)..(100,560)--cycle;
  fill fullcircle scaled 300 shifted (250,250);
  label("top", (250,600));
  draw (0,0)--(500,0); % preview stroke: not exported
  setbounds currentpicture to (0,0)--(500,0)--(500,700)--(0,700)--cycle;
endfig;
end
