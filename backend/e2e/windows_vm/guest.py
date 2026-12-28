"""在 Windows 虚拟机的桌面会话里跑一步测试（janus_tests.py 用 pythonw 打开它，所以没有窗口）。

    pythonw guest.py <名字>     # 读 C:\\janus-run\\steps\\<名字>.json，写同名的 .log，最后写 .done
"""

import json
import os
import subprocess
import sys
import time

STEPS = r"C:\janus-run\steps"


def main(name):
    at = os.path.join(STEPS, name)
    with open(at + ".json", encoding="utf-8") as f:
        step = json.load(f)
    began, code = time.monotonic(), 0
    env = {**os.environ, **step["env"]}
    with open(at + ".log", "wb", buffering=0) as log:
        try:
            for command in step["commands"]:
                left = step["limit"] - (time.monotonic() - began)
                log.write(f"\n> {' '.join(command['argv'])}\n".encode())
                # 有一个看不见的控制台，它启动的程序就不会各开一个窗口。
                child = subprocess.Popen(command["argv"], cwd=command["cwd"], env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log,
                                         creationflags=subprocess.CREATE_NO_WINDOW)
                try:
                    code = child.wait(max(left, 1))
                except subprocess.TimeoutExpired:
                    subprocess.run(["taskkill", "/T", "/F", "/PID", str(child.pid)], capture_output=True, creationflags=subprocess.CREATE_NO_WINDOW)
                    log.write(f"\n超过 {step['limit']} 秒没有结束，已停掉\n".encode())
                    code = 124
                if code:
                    break
        except OSError as e:
            log.write(f"\n没能启动：{e}\n".encode())
            code = 127
    with open(at + ".new", "w", encoding="utf-8") as f:
        json.dump({"code": code, "seconds": time.monotonic() - began}, f)
    os.replace(at + ".new", at + ".done")


if __name__ == "__main__":
    main(sys.argv[1])
