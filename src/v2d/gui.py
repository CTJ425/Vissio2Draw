"""Tkinter GUI for Visio2Draw."""
import os
import sys
import threading
import tkinter as tk
from tkinter import ttk, filedialog, messagebox
from tkinter.scrolledtext import ScrolledText

from .loader import load_documents
from .cli import process_document


class Visio2DrawGUI:
    def __init__(self, root):
        self.root = root
        self.root.title("Visio2Draw - Stencil Converter to draw.io / SVG / PNG")
        self.root.geometry("780;600".replace(";", "x"))
        self.root.minsize(650, 480)

        self.input_paths = []

        self._build_ui()

    def _build_ui(self):
        # 1. Input section
        input_frame = ttk.LabelFrame(self.root, text="Input Files / Folders", padding=8)
        input_frame.pack(fill=tk.BOTH, expand=False, padx=10, pady=5)

        self.input_listbox = tk.Listbox(input_frame, height=5, selectmode=tk.EXTENDED)
        self.input_listbox.pack(side=tk.LEFT, fill=tk.BOTH, expand=True)

        scrollbar = ttk.Scrollbar(input_frame, orient=tk.VERTICAL, command=self.input_listbox.yview)
        scrollbar.pack(side=tk.LEFT, fill=tk.Y)
        self.input_listbox.config(yscrollcommand=scrollbar.set)

        btn_box = ttk.Frame(input_frame, padding=(6, 0))
        btn_box.pack(side=tk.RIGHT, fill=tk.Y)

        ttk.Button(btn_box, text="Add Files...", command=self._add_files).pack(fill=tk.X, pady=2)
        ttk.Button(btn_box, text="Add Folder...", command=self._add_folder).pack(fill=tk.X, pady=2)
        ttk.Button(btn_box, text="Remove", command=self._remove_selected).pack(fill=tk.X, pady=2)
        ttk.Button(btn_box, text="Clear All", command=self._clear_all).pack(fill=tk.X, pady=2)

        # 2. Output and Options section
        opts_frame = ttk.LabelFrame(self.root, text="Options & Output", padding=8)
        opts_frame.pack(fill=tk.X, padx=10, pady=5)

        # Output dir
        dir_frame = ttk.Frame(opts_frame)
        dir_frame.pack(fill=tk.X, pady=4)
        ttk.Label(dir_frame, text="Output Directory:").pack(side=tk.LEFT)
        self.out_dir_var = tk.StringVar(value=os.path.abspath("output"))
        ttk.Entry(dir_frame, textvariable=self.out_dir_var).pack(side=tk.LEFT, fill=tk.X, expand=True, padx=6)
        ttk.Button(dir_frame, text="Browse...", command=self._browse_output).pack(side=tk.RIGHT)

        # Formats
        fmt_frame = ttk.Frame(opts_frame)
        fmt_frame.pack(fill=tk.X, pady=4)
        ttk.Label(fmt_frame, text="Formats:").pack(side=tk.LEFT)

        self.fmt_drawio_var = tk.BooleanVar(value=True)
        self.fmt_svg_var = tk.BooleanVar(value=False)
        self.fmt_png_var = tk.BooleanVar(value=False)

        ttk.Checkbutton(fmt_frame, text="draw.io (.xml)", variable=self.fmt_drawio_var).pack(side=tk.LEFT, padx=8)
        ttk.Checkbutton(fmt_frame, text="SVG", variable=self.fmt_svg_var).pack(side=tk.LEFT, padx=8)
        ttk.Checkbutton(fmt_frame, text="PNG", variable=self.fmt_png_var).pack(side=tk.LEFT, padx=8)

        # DPI & Banner checkbox
        extra_frame = ttk.Frame(opts_frame)
        extra_frame.pack(fill=tk.X, pady=4)

        ttk.Label(extra_frame, text="Raster DPI:").pack(side=tk.LEFT)
        self.dpi_var = tk.StringVar(value="150")
        ttk.Entry(extra_frame, textvariable=self.dpi_var, width=6).pack(side=tk.LEFT, padx=6)

        self.all_masters_var = tk.BooleanVar(value=False)
        ttk.Checkbutton(extra_frame, text="Include banner / copyright masters", variable=self.all_masters_var).pack(side=tk.LEFT, padx=16)

        # 3. Action and Progress
        action_frame = ttk.Frame(self.root, padding=(10, 4))
        action_frame.pack(fill=tk.X)

        self.start_btn = ttk.Button(action_frame, text="Start Conversion", command=self._start_conversion)
        self.start_btn.pack(side=tk.LEFT, padx=4)

        self.progress = ttk.Progressbar(action_frame, mode="indeterminate")
        self.progress.pack(side=tk.LEFT, fill=tk.X, expand=True, padx=8)

        # 4. Log console
        log_frame = ttk.LabelFrame(self.root, text="Conversion Log", padding=6)
        log_frame.pack(fill=tk.BOTH, expand=True, padx=10, pady=5)

        self.log_text = ScrolledText(log_frame, wrap=tk.WORD, height=10, state=tk.DISABLED)
        self.log_text.pack(fill=tk.BOTH, expand=True)

    def _add_files(self):
        files = filedialog.askopenfilenames(
            title="Select Visio Files or Archives",
            filetypes=[("Visio & Archives", "*.vss;*.vssx;*.vsd;*.vsdx;*.zip"),
                       ("All Files", "*.*")]
        )
        for f in files:
            if f and f not in self.input_paths:
                self.input_paths.append(f)
                self.input_listbox.insert(tk.END, f)

    def _add_folder(self):
        d = filedialog.askdirectory(title="Select Folder containing Visio Stencils")
        if d and d not in self.input_paths:
            self.input_paths.append(d)
            self.input_listbox.insert(tk.END, f"[Folder] {d}")

    def _remove_selected(self):
        sel = list(self.input_listbox.curselection())
        for idx in reversed(sel):
            self.input_listbox.delete(idx)
            del self.input_paths[idx]

    def _clear_all(self):
        self.input_listbox.delete(0, tk.END)
        self.input_paths.clear()

    def _browse_output(self):
        d = filedialog.askdirectory(title="Select Output Directory")
        if d:
            self.out_dir_var.set(d)

    def log(self, text: str, end: str = "\n"):
        def append():
            self.log_text.config(state=tk.NORMAL)
            self.log_text.insert(tk.END, text + end)
            self.log_text.see(tk.END)
            self.log_text.config(state=tk.DISABLED)
        self.root.after(0, append)

    def _start_conversion(self):
        if not self.input_paths:
            messagebox.showwarning("No Inputs", "Please add at least one Visio file or folder to convert.")
            return

        out_dir = self.out_dir_var.get().strip()
        if not out_dir:
            messagebox.showwarning("No Output", "Please choose an output directory.")
            return

        try:
            dpi = int(self.dpi_var.get().strip())
        except ValueError:
            messagebox.showerror("Invalid DPI", "DPI must be an integer (e.g. 150).")
            return

        drawio = self.fmt_drawio_var.get()
        svg = self.fmt_svg_var.get()
        png = self.fmt_png_var.get()

        if not any((drawio, svg, png)):
            messagebox.showwarning("No Format", "Please select at least one output format.")
            return

        if drawio and svg and png:
            fmt = "all"
        elif drawio:
            fmt = "drawio"
        elif svg:
            fmt = "svg"
        else:
            fmt = "png"

        all_masters = self.all_masters_var.get()

        self.start_btn.config(state=tk.DISABLED)
        self.progress.start(10)
        self.log(f"Starting conversion to {out_dir}...")

        def run():
            try:
                for inp in self.input_paths:
                    doc_items = load_documents(inp)
                    for label, doc in doc_items:
                        process_document(
                            label=label,
                            doc=doc,
                            out_dir=out_dir,
                            fmt=fmt,
                            dpi=dpi,
                            all_masters=all_masters,
                            log_fn=lambda txt, end="\n", flush=False: self.log(txt, end=end)
                        )
                self.log("\nConversion completed successfully!")
                self.root.after(0, lambda: messagebox.showinfo("Completed", "All stencils converted successfully!"))
            except Exception as e:
                self.log(f"\nError: {e}")
                self.root.after(0, lambda: messagebox.showerror("Error", str(e)))
            finally:
                self.root.after(0, lambda: self.progress.stop())
                self.root.after(0, lambda: self.start_btn.config(state=tk.NORMAL))

        threading.Thread(target=run, daemon=True).start()


def main():
    root = tk.Tk()
    app = Visio2DrawGUI(root)
    root.mainloop()


if __name__ == "__main__":
    main()
