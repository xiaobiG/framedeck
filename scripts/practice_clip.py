"""Generate the bundled practice clip exclusively from the project renderer."""
from pathlib import Path
import subprocess
import tempfile


def render(maker, iconset, ffmpeg, output):
    # A quiet, deterministic surf sound. The silent lead-in and changing
    # amplitude also make the sample useful for checking timeline alignment.
    swells = [(1.5, .45, .60), (2.2, .18, .21), (3.5, .31, .83), (4.2, .4, .35),
              (5.7, .12, .32), (6.7, .56, .93), (7.8, .31, .47), (9.4, .26, .71),
              (10.2, .5, .4), (11.1, .24, .22)]
    gain = "+".join(f"{level}*exp(-pow((t-{time})/{width},2))" for time, width, level in swells)
    surf = ("anoisesrc=d=12:r=48000:c=pink:s=716:a=0.10,highpass=f=84,lowpass=f=4400,"
            f"aeval='val(0)*(0.01+{gain})',afade=t=in:st=0.45:d=0.6,afade=t=out:st=11:d=1")
    with subprocess.Popen([maker, iconset], stdout=subprocess.PIPE) as renderer:
        try:
            subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "rawvideo", "-pix_fmt", "bgra",
                            "-s", "1600x900", "-r", "24", "-i", "pipe:0",
                            "-f", "lavfi", "-i", surf, "-c:a", "aac", "-b:a", "112k", "-vf",
                            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                            "-color_range", "tv", "-color_primaries", "bt709", "-color_trc", "bt709",
                            "-colorspace", "bt709", "-c:v", "libx264", "-threads:v", "4",
                            "-preset", "veryfast", "-crf", "17", "-g", "48", "-movflags", "+faststart",
                            "-y", output], stdin=renderer.stdout, check=True)
        finally:
            renderer.stdout.close()
        if renderer.wait() != 0:
            raise SystemExit("Could not generate app artwork")


if __name__ == "__main__":
    build = Path(__file__).resolve().parents[1] / "build"
    with tempfile.TemporaryDirectory(dir=build) as folder:
        clip = Path(folder) / "FrameDeck-demo.mp4"
        render(build / "FrameDeckArt.exe", folder, build / "Tools/ffmpeg.exe", clip)
        clip.replace(build / "Tools" / clip.name)
