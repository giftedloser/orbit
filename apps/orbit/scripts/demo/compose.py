# Composites the demo: intro card, the recorded window on the backdrop with
# captions timed from marks.txt, outro card. Run in the work folder (reads
# demo.mov, marks.txt, gfx/; writes Orbit-demo-silent.mp4).
import subprocess, sys
marks = {}
order = []
for line in open("marks.txt"):
    p = line.split()
    if p and p[0] == "mark":
        marks[p[2]] = float(p[1]); order.append(p[2])
T0 = 2.3
END = marks["end"] + 0.45
D = END - T0
FADE = 0.3
inputs = ["-loop","1","-framerate","30","-t",f"{D:.3f}","-i","gfx/bg.png",
          "-ss",f"{T0}","-t",f"{D:.3f}","-i","demo.mov",
          "-loop","1","-framerate","30","-t","3.2","-i","gfx/intro.png",
          "-loop","1","-framerate","30","-t","3.5","-i","gfx/outro.png"]
f = ["[1:v]setpts=PTS-STARTPTS,format=rgba[win]",
     "[0:v][win]overlay=240:196:format=auto[m0]"]
cur = "m0"; idx = 4
caps = [k for k in order if k != "end"]
for i, k in enumerate(caps):
    s = max(0.5, marks[k] - T0 - 0.1)
    e = (marks[caps[i+1]] - T0 - 0.25) if i + 1 < len(caps) else D - 0.2
    dur = e - s
    inputs += ["-loop","1","-framerate","30","-t",f"{dur:.3f}","-i",f"gfx/cap-{k}.png"]
    f.append(f"[{idx}:v]format=rgba,fade=t=in:st=0:d={FADE}:alpha=1,"
             f"fade=t=out:st={dur-FADE:.3f}:d={FADE}:alpha=1,setpts=PTS-STARTPTS+{s:.3f}/TB[c{i}]")
    f.append(f"[{cur}][c{i}]overlay=0:0:eof_action=pass[m{i+1}]")
    cur = f"m{i+1}"; idx += 1
f.append(f"[{cur}]format=yuv420p,settb=1/30[main]")
f.append("[2:v]format=yuv420p,settb=1/30[intro]")
f.append("[3:v]format=yuv420p,settb=1/30[outro]")
X = 0.8
f.append(f"[intro][main]xfade=transition=fade:duration={X}:offset={3.2-X:.3f}[im]")
f.append(f"[im][outro]xfade=transition=fade:duration={X}:offset={3.2-X+D-X:.3f},fade=t=out:st={3.2-X+D-X+3.5-0.6:.3f}:d=0.6[v]")
cmd = ["ffmpeg","-v","error","-y",*inputs,"-filter_complex",";".join(f),"-map","[v]",
       "-r","30","-c:v","libx264","-preset","slow","-crf","16","-tune","animation",
       "-pix_fmt","yuv420p","-movflags","+faststart","Orbit-demo-silent.mp4"]
print(f"main {D:.2f}s, total ~{3.2-X+D-X+3.5:.2f}s")
subprocess.run(cmd, check=True)
