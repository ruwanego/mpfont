% the bottom edge is straight in Light (bulge 0) and curved in Bold: it is
% written as a curve in both masters
input common;
beginfig(0);
  charwd := 600;
  fill (60,0)..controls (220,-bulge) and (380,-bulge)..(540,0)
       --(540,700)--(60,700)--cycle;
endfig;
end
